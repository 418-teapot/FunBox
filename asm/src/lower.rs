//! Two-pass label resolution and instruction word lowering.

use std::collections::HashMap;

use isa::{FieldKind, Instruction, SemanticInst, offset_bounds};

use crate::error::{SourceError, SourceErrorKind};
use crate::sema::{CheckedInst, CheckedItem};
use crate::span::Span;

struct PendingEntry {
    checked: CheckedInst,
}

/// Resolves labels in two passes and emits encoded [`Instruction`]s.
///
/// # Errors
///
/// Returns a [`SourceError`] on duplicate, dangling, undefined, or
/// out-of-range branch targets.
pub fn lower(
    items: &[CheckedItem],
    lines: &[&str],
) -> Result<Vec<Instruction>, SourceError> {
    let mut labels: HashMap<&str, usize> = HashMap::new();
    let mut pending_labels: Vec<(&str, Span)> = Vec::new();
    let mut entries: Vec<PendingEntry> = Vec::new();

    for item in items {
        match item {
            CheckedItem::Label(label) => {
                let name = label.name.value.as_str();
                if labels.contains_key(name) {
                    return Err(SourceError::new(
                        label.span,
                        line_of(lines, label.span.line),
                        SourceErrorKind::DuplicateLabel(name.to_owned()),
                    ));
                }
                labels.insert(name, entries.len());
                pending_labels.push((name, label.span));
            }
            CheckedItem::Inst(inst) => {
                pending_labels.clear();
                entries.push(PendingEntry {
                    checked: CheckedInst {
                        instruction: inst.instruction,
                        branch_target: inst.branch_target.clone(),
                        span: inst.span,
                    },
                });
            }
        }
    }

    if let Some(&(name, span)) = pending_labels.first() {
        return Err(SourceError::new(
            span,
            line_of(lines, span.line),
            SourceErrorKind::DanglingLabel(name.to_owned()),
        ));
    }

    let mut out = Vec::with_capacity(entries.len());
    for (idx, entry) in entries.into_iter().enumerate() {
        let Some(target) = entry.checked.branch_target else {
            out.push(entry.checked.instruction);
            continue;
        };

        let Some(&target_idx) = labels.get(target.value.as_str()) else {
            return Err(SourceError::new(
                target.span,
                line_of(lines, target.span.line),
                SourceErrorKind::UndefinedLabel(target.value),
            ));
        };

        let resolved = resolve_branch(
            entry.checked.instruction,
            idx,
            target_idx,
            &target.value,
            target.span,
            line_of(lines, target.span.line),
        )?;
        out.push(resolved);
    }

    Ok(out)
}

fn resolve_branch(
    instruction: Instruction,
    current_idx: usize,
    target_idx: usize,
    target_name: &str,
    target_span: Span,
    line_text: &str,
) -> Result<Instruction, SourceError> {
    let SemanticInst::Br { guard, .. } =
        instruction.semantic().map_err(|error| {
            SourceError::new(
                target_span,
                line_text,
                SourceErrorKind::Encoding(error),
            )
        })?
    else {
        return Err(SourceError::new(
            target_span,
            line_text,
            SourceErrorKind::Encoding(isa::Error::InvalidEncoding),
        ));
    };

    let (min, max) = instruction
        .spec()
        .format
        .fields
        .iter()
        .find(|field| field.kind == FieldKind::Offset)
        .and_then(|field| offset_bounds(field.width()))
        .ok_or_else(|| {
            SourceError::new(
                target_span,
                line_text,
                SourceErrorKind::InvalidOffset(format!("^{target_name}")),
            )
        })?;

    let out_of_range = || {
        SourceError::new(
            target_span,
            line_text,
            SourceErrorKind::OffsetOutOfRange {
                text: format!("^{target_name}"),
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

    SemanticInst::Br {
        guard,
        offset: delta,
    }
    .encode()
    .map_err(|error| match error {
        isa::Error::TooWide(_) => out_of_range(),
        other => SourceError::new(
            target_span,
            line_text,
            SourceErrorKind::Encoding(other),
        ),
    })
}

fn line_of<'a>(lines: &[&'a str], line_num: usize) -> &'a str {
    lines.get(line_num.saturating_sub(1)).copied().unwrap_or("")
}
