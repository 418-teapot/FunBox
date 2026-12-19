//! Template-driven assembly and disassembly of instructions.

mod cursor;
mod error;
mod template;

#[cfg(test)]
mod test;

use crate::{Instruction, InstructionSpec};

use self::cursor::Cursor;
use self::template::{Mismatch, Template, read_leading_predicate};

pub use self::error::{SourceError, SourceErrorKind};

/// Assembles `source`, which holds one instruction per line.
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
    let mut instructions = Vec::new();

    for (index, line) in source.lines().enumerate() {
        let number = index + 1;
        let text = line.split_once('#').map_or(line, |(text, _)| text);

        if text.trim().is_empty() {
            continue;
        }

        let mut cursor = Cursor::new(text);
        cursor.skip_blanks();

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

        let (name, candidates) = find_templates(&templates, &cursor)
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

            match template
                .read_after_lead(&mut attempt, lead.map(|(_, value)| value))
            {
                Ok(instruction) => {
                    assembled = Some(instruction);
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

        let Some(instruction) = assembled else {
            let err = best_error.unwrap_or_else(|| {
                Mismatch::at(
                    0,
                    SourceErrorKind::UnknownInstruction(name.to_owned()),
                )
            });

            return Err(SourceError::new(number, text, err.position, err.kind));
        };

        instructions.push(instruction);
    }

    Ok(instructions)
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

/// The canonical text of `instruction`, which [`assemble`] reads back. An
/// immediate is written as eight lowercase hexadecimal digits.
#[must_use]
pub fn text(instruction: &Instruction) -> String {
    Template::new(instruction.spec()).write(instruction)
}

/// The canonical text of `instructions`, one instruction per line.
#[must_use]
pub fn disassemble(instructions: &[Instruction]) -> String {
    let mut templates: Vec<Template> = Vec::new();
    let mut output = String::new();

    for instruction in instructions {
        let index = template_of(&mut templates, instruction.spec());

        output.push_str(&templates[index].write(instruction));
        output.push('\n');
    }

    output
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
