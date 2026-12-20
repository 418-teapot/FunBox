//! Template-driven assembly and disassembly of instructions.

mod cursor;
mod error;
mod template;

#[cfg(test)]
mod test;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;

use crate::value::{offset_bounds, offset_code};
use crate::{Instruction, InstructionSpec, Operation};

use self::cursor::Cursor;
use self::template::{
    BranchTarget, Mismatch, Template, is_label_name, read_leading_predicate,
};

pub use self::error::{SourceError, SourceErrorKind};

struct PendingEntry<'a> {
    instruction: Instruction,
    branch: Option<(BranchTarget, usize, &'a str)>,
}

/// Assembles `source`, which holds standalone `^label:` lines and instructions.
///
/// # Errors
///
/// Returns a [`SourceError`] that states the line and the column of the text
/// that does not assemble.
pub fn assemble(source: &str) -> Result<Vec<Instruction>, SourceError> {
    let templates: Vec<Template> = crate::INSTRUCTIONS
        .iter()
        .map(|spec| Template::new(spec))
        .collect();
    let mut labels: HashMap<&str, usize> = HashMap::new();
    let mut pending_labels: Vec<(&str, usize, usize, &str)> = Vec::new();
    let mut entries: Vec<PendingEntry<'_>> = Vec::new();

    for (index, line) in source.lines().enumerate() {
        let number = index + 1;
        let text = line.split_once('#').map_or(line, |(text, _)| text);

        if text.trim().is_empty() {
            continue;
        }

        let mut cursor = Cursor::new(text);
        cursor.skip_blanks();

        if cursor.peek() == Some('^') {
            parse_label_line(
                number,
                text,
                &mut cursor,
                entries.len(),
                &mut labels,
                &mut pending_labels,
            )?;
            continue;
        }

        let entry = parse_instruction_line(&templates, number, text, cursor)?;
        pending_labels.clear();
        entries.push(entry);
    }

    if let Some((name, line, caret, line_text)) =
        pending_labels.first().copied()
    {
        return Err(SourceError::new(
            line,
            line_text,
            caret,
            SourceErrorKind::DanglingLabel(name.to_owned()),
        ));
    }

    resolve_branches(entries, &labels)
}

fn parse_label_line<'a>(
    number: usize,
    text: &'a str,
    cursor: &mut Cursor<'a>,
    inst_idx: usize,
    labels: &mut HashMap<&'a str, usize>,
    pending_labels: &mut Vec<(&'a str, usize, usize, &'a str)>,
) -> Result<(), SourceError> {
    let caret = cursor.pos();
    cursor.bump();
    let name = cursor
        .take_while(|character| !character.is_whitespace() && character != ':');
    if !is_label_name(name) {
        return Err(SourceError::new(
            number,
            text,
            caret,
            SourceErrorKind::InvalidLabel(format!("^{name}")),
        ));
    }
    if !cursor.eat(":") {
        return Err(SourceError::new(
            number,
            text,
            cursor.pos(),
            SourceErrorKind::Expected("\":\"".to_owned()),
        ));
    }
    cursor.skip_blanks();
    if !cursor.at_end() {
        let rest = cursor.rest().trim_end_matches([' ', '\t']);
        return Err(SourceError::new(
            number,
            text,
            cursor.pos(),
            SourceErrorKind::LabelNotStandalone(rest.to_owned()),
        ));
    }
    if labels.contains_key(name) {
        return Err(SourceError::new(
            number,
            text,
            caret,
            SourceErrorKind::DuplicateLabel(name.to_owned()),
        ));
    }
    labels.insert(name, inst_idx);
    pending_labels.push((name, number, caret, text));
    Ok(())
}

fn parse_instruction_line<'a>(
    templates: &[Template],
    number: usize,
    text: &'a str,
    mut cursor: Cursor<'a>,
) -> Result<PendingEntry<'a>, SourceError> {
    let lead = if cursor.peek() == Some('@') {
        let at = cursor.pos();
        cursor.bump();

        let value = read_leading_predicate(&mut cursor).map_err(|err| {
            SourceError::new(number, text, err.position, err.kind)
        })?;
        cursor.skip_blanks();

        Some((at, value))
    } else {
        None
    };

    let (name, candidates) = find_templates(templates, &cursor)
        .map_err(|(pos, kind)| SourceError::new(number, text, pos, kind))?;

    let candidates: Vec<&Template> = if let Some((at, _)) = lead {
        let predicated: Vec<&Template> = candidates
            .into_iter()
            .filter(|template| template.has_lead())
            .collect();

        if predicated.is_empty() {
            return Err(SourceError::new(
                number,
                text,
                at,
                SourceErrorKind::UnexpectedPredicate(name.to_owned()),
            ));
        }

        predicated
    } else {
        candidates
    };

    let mut best_error: Option<Mismatch> = None;
    let mut assembled = None;

    for template in candidates {
        let mut attempt = cursor.clone();

        match template.read_after_lead(&mut attempt, lead.map(|(_, v)| v)) {
            Ok(parsed) => {
                assembled = Some(parsed);
                break;
            }
            Err(error) => {
                best_error = Some(match best_error {
                    None => error,
                    Some(current) => pick_better_error(current, error),
                });
            }
        }
    }

    let Some((instruction, branch_target)) = assembled else {
        let err = best_error.unwrap_or_else(|| {
            Mismatch::at(
                0,
                SourceErrorKind::UnknownInstruction(name.to_owned()),
            )
        });

        return Err(SourceError::new(number, text, err.position, err.kind));
    };

    Ok(PendingEntry {
        instruction,
        branch: branch_target.map(|target| (target, number, text)),
    })
}

fn resolve_branches(
    entries: Vec<PendingEntry<'_>>,
    labels: &HashMap<&str, usize>,
) -> Result<Vec<Instruction>, SourceError> {
    let mut instructions = Vec::with_capacity(entries.len());
    for (idx, entry) in entries.into_iter().enumerate() {
        let Some((target, line, line_text)) = entry.branch else {
            instructions.push(entry.instruction);
            continue;
        };

        let Some(&target_idx) = labels.get(target.label.as_str()) else {
            return Err(SourceError::new(
                line,
                line_text,
                target.position,
                SourceErrorKind::UndefinedLabel(target.label),
            ));
        };

        let instruction = resolve_branch_instruction(
            entry.instruction,
            idx,
            target_idx,
            &target,
            line,
            line_text,
        )?;
        instructions.push(instruction);
    }

    Ok(instructions)
}

fn resolve_branch_instruction(
    instruction: Instruction,
    current_idx: usize,
    target_idx: usize,
    target: &BranchTarget,
    line: usize,
    line_text: &str,
) -> Result<Instruction, SourceError> {
    let offset_field = instruction.spec().field("offset").ok_or_else(|| {
        SourceError::new(
            line,
            line_text,
            target.position,
            SourceErrorKind::Encoding(crate::Error::UnknownField(
                "offset".to_owned(),
            )),
        )
    })?;
    let (min, max) = offset_bounds(offset_field.width()).ok_or_else(|| {
        SourceError::new(
            line,
            line_text,
            target.position,
            SourceErrorKind::InvalidOffset(format!("^{}", target.label)),
        )
    })?;
    let out_of_range = || {
        SourceError::new(
            line,
            line_text,
            target.position,
            SourceErrorKind::OffsetOutOfRange {
                text: format!("^{}", target.label),
                min,
                max,
            },
        )
    };

    let target_i128 = i128::try_from(target_idx).map_err(|_| out_of_range())?;
    let current_i128 =
        i128::try_from(current_idx).map_err(|_| out_of_range())?;
    let delta = i32::try_from(target_i128 - current_i128)
        .map_err(|_| out_of_range())?;
    let code =
        offset_code(delta, offset_field.width()).ok_or_else(out_of_range)?;
    let word = (instruction.word() & !offset_field.mask())
        | (code << offset_field.lsb);

    Instruction::new(instruction.spec(), word).map_err(|err| {
        SourceError::new(
            line,
            line_text,
            target.position,
            SourceErrorKind::Encoding(err),
        )
    })
}

fn find_templates<'a>(
    templates: &'a [Template],
    cursor: &Cursor<'_>,
) -> Result<(&'static str, Vec<&'a Template>), (usize, SourceErrorKind)> {
    let mut probe = cursor.clone();

    if probe.rest().contains('=') {
        let _ = probe.take_while(|character| character != '=');
        let _ = probe.eat("=");
        probe.skip_blanks();
    }

    let start = probe.pos();
    let name = probe.take_while(is_name_char);

    if name.is_empty() {
        return Err((
            start,
            SourceErrorKind::Expected("an instruction name".to_owned()),
        ));
    }

    let candidates: Vec<&'a Template> = templates
        .iter()
        .filter(|template| template.spec().name == name)
        .collect();

    if candidates.is_empty() {
        return Err((
            start,
            SourceErrorKind::UnknownInstruction(name.to_owned()),
        ));
    }

    Ok((candidates[0].spec().name, candidates))
}

fn pick_better_error(current: Mismatch, candidate: Mismatch) -> Mismatch {
    use std::cmp::Ordering;

    match candidate.progress.cmp(&current.progress) {
        Ordering::Greater => candidate,
        Ordering::Less => current,
        Ordering::Equal => {
            if prefers_candidate(&current.kind, &candidate.kind) {
                candidate
            } else {
                current
            }
        }
    }
}

fn prefers_candidate(
    current: &SourceErrorKind,
    candidate: &SourceErrorKind,
) -> bool {
    let current_rank = error_rank(current);
    let candidate_rank = error_rank(candidate);

    if candidate_rank != current_rank {
        return candidate_rank > current_rank;
    }

    match (current, candidate) {
        (
            SourceErrorKind::InvalidRegister(token),
            SourceErrorKind::InvalidImmediate(_)
            | SourceErrorKind::InvalidOffset(_),
        ) => !crate::is_reserved_register_name(token),
        (
            SourceErrorKind::InvalidImmediate(_)
            | SourceErrorKind::InvalidOffset(_),
            SourceErrorKind::InvalidRegister(token),
        ) => crate::is_reserved_register_name(token),
        _ => false,
    }
}

const fn error_rank(kind: &SourceErrorKind) -> u8 {
    match kind {
        SourceErrorKind::RegisterOutOfRange(_)
        | SourceErrorKind::ImmediateOutOfRange(_)
        | SourceErrorKind::OffsetOutOfRange { .. } => 2,
        SourceErrorKind::InvalidRegister(_)
        | SourceErrorKind::InvalidImmediate(_)
        | SourceErrorKind::InvalidOffset(_) => 1,
        _ => 0,
    }
}

/// The canonical text of `instruction`.
///
/// Immediates use eight lowercase hex digits; branches format their signed
/// instruction-count offset (use [`disassemble`] for `^bbN:` round-trips).
#[must_use]
pub fn text(instruction: &Instruction) -> String {
    Template::new(instruction.spec()).write(instruction)
}

/// The canonical text of `instructions`, reconstructing `^bbN:` labels for
/// in-range branch targets in ascending address order.
#[must_use]
pub fn disassemble(instructions: &[Instruction]) -> String {
    let mut targets = BTreeSet::new();
    for (idx, instruction) in instructions.iter().enumerate() {
        if instruction.spec().operation == Operation::Br
            && let Some(offset) = instruction.offset_of("offset")
            && let Some(target) =
                resolve_target(idx, offset, instructions.len())
        {
            targets.insert(target);
        }
    }

    let label_map: BTreeMap<usize, usize> = targets
        .into_iter()
        .enumerate()
        .map(|(bb, addr)| (addr, bb))
        .collect();

    let mut templates: Vec<Template> = Vec::new();
    let mut output = String::new();

    for (idx, instruction) in instructions.iter().enumerate() {
        if let Some(bb) = label_map.get(&idx) {
            let _ = writeln!(output, "^bb{bb}:");
        }
        let index = template_of(&mut templates, instruction.spec());
        let branch_label = if instruction.spec().operation == Operation::Br {
            instruction
                .offset_of("offset")
                .and_then(|offset| {
                    resolve_target(idx, offset, instructions.len())
                })
                .and_then(|target| label_map.get(&target))
                .map(|bb| format!("^bb{bb}"))
        } else {
            None
        };

        output.push_str(
            &templates[index]
                .write_with_branch_label(instruction, branch_label.as_deref()),
        );
        output.push('\n');
    }

    output
}

fn resolve_target(idx: usize, offset: i32, len: usize) -> Option<usize> {
    let target = i128::try_from(idx).ok()? + i128::from(offset);
    if target < 0 {
        return None;
    }
    let target_usize = usize::try_from(target).ok()?;
    (target_usize < len).then_some(target_usize)
}

fn template_of(
    templates: &mut Vec<Template>,
    spec: &'static InstructionSpec,
) -> usize {
    if let Some(index) = templates
        .iter()
        .position(|template| std::ptr::eq(template.spec(), spec))
    {
        return index;
    }

    templates.push(Template::new(spec));

    templates.len() - 1
}

const fn is_name_char(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}
