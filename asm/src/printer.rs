//! Canonical disassembly printer driven by [`isa::SyntaxSpec`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use isa::{
    CachePolicy, ElementKind, ElementSpec, Extension, FieldKind, FieldSpec,
    Instruction, InstructionSpec, PREDICATE_TRUE, RoundingMode, SemanticInst,
    SlotSpec, Value,
};

/// The canonical text of `instruction`.
///
/// Immediates use eight lowercase hex digits; branches format their signed
/// instruction-count offset (use [`disassemble`] for `^bbN:` round-trips).
#[must_use]
pub fn text(instruction: &Instruction) -> String {
    format_instruction(instruction, None)
}

/// The canonical text of `instructions`, reconstructing `^bbN:` labels for
/// in-range branch targets in ascending address order.
#[must_use]
pub fn disassemble(instructions: &[Instruction]) -> String {
    let mut targets = BTreeSet::new();
    for (idx, instruction) in instructions.iter().enumerate() {
        if let Ok(SemanticInst::Br { offset, .. }) = instruction.semantic()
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

    let mut output = String::new();
    for (idx, instruction) in instructions.iter().enumerate() {
        if let Some(bb) = label_map.get(&idx) {
            let _ = writeln!(output, "^bb{bb}:");
        }
        let branch_label = if let Ok(SemanticInst::Br { offset, .. }) =
            instruction.semantic()
        {
            resolve_target(idx, offset, instructions.len())
                .and_then(|target| label_map.get(&target))
                .map(|bb| format!("^bb{bb}"))
        } else {
            None
        };

        output.push_str(&format_instruction(
            instruction,
            branch_label.as_deref(),
        ));
        output.push('\n');
    }

    output
}

fn format_instruction(
    instruction: &Instruction,
    branch_label: Option<&str>,
) -> String {
    let spec = instruction.spec();
    let syntax = spec.format.syntax;
    let mut out = String::new();

    if let Some(guard) = syntax.guard {
        let pred = instruction.predicate_of(guard.pred);
        let inv = guard
            .inverted
            .and_then(|name| instruction.flag_of(name))
            .unwrap_or(false);
        if let Some(index) = pred
            && (index != PREDICATE_TRUE || inv)
        {
            out.push('@');
            if inv {
                out.push('!');
            }
            write_predicate(&mut out, index);
            out.push(' ');
        }
    }

    if !syntax.lhs.is_empty() {
        for (idx, slot) in syntax.lhs.iter().copied().enumerate() {
            if idx > 0 {
                out.push_str(", ");
            }
            write_slot(&mut out, spec, instruction, slot, None);
        }
        out.push_str(" = ");
    }

    out.push_str(spec.name);
    for mod_spec in syntax.modifiers {
        let Some(field) = spec.field(mod_spec.field) else {
            continue;
        };
        let Some(value) = instruction.value(field.name) else {
            continue;
        };
        write_modifier(&mut out, instruction, field, value);
    }

    if !syntax.operands.is_empty() {
        out.push(' ');
        for (idx, slot) in syntax.operands.iter().copied().enumerate() {
            if idx > 0 {
                out.push_str(", ");
            }
            write_slot(&mut out, spec, instruction, slot, branch_label);
        }
    }

    if let Some(suffix) = syntax.suffix {
        out.push_str(" : ");
        write_slot(&mut out, spec, instruction, suffix, None);
    }

    out
}

fn write_slot(
    out: &mut String,
    spec: &InstructionSpec,
    instruction: &Instruction,
    slot: SlotSpec,
    branch_label: Option<&str>,
) {
    match slot {
        SlotSpec::Field(name) => {
            let Some(field) = spec.field(name) else {
                return;
            };
            let Some(value) = instruction.value(name) else {
                return;
            };
            if field.kind == FieldKind::Offset
                && let Some(label) = branch_label
            {
                out.push_str(label);
            } else {
                write_operand(out, value);
            }
        }
        SlotSpec::Element(label) => {
            let Some(element) =
                spec.format.elements.iter().find(|el| el.label == label)
            else {
                return;
            };
            write_element(out, element, instruction);
        }
    }
}

fn write_modifier(
    out: &mut String,
    instruction: &Instruction,
    field: &FieldSpec,
    value: Value,
) {
    let operation = instruction.spec().operation;
    match (field.kind, value) {
        (FieldKind::Type, Value::Type(kind)) => {
            out.push('.');
            out.push_str(kind.name());
        }
        (FieldKind::Condition, Value::Condition(cond)) => {
            let is_int = matches!(
                instruction.semantic(),
                Ok(SemanticInst::Cmp { ty, .. }) if ty.is_integer()
            );
            let name = if is_int {
                cond.int_name().unwrap_or_else(|| cond.float_name())
            } else {
                cond.float_name()
            };
            out.push('.');
            out.push_str(name);
        }
        (FieldKind::Space, Value::Space(space)) => {
            out.push('.');
            out.push_str(space.name());
        }
        (FieldKind::Cache, Value::Cache(policy))
            if CachePolicy::default_for(operation) != Some(policy) =>
        {
            out.push('.');
            out.push_str(policy.name());
        }
        (FieldKind::Rounding, Value::Rounding(mode))
            if mode != RoundingMode::None =>
        {
            out.push('.');
            out.push_str(mode.name());
        }
        (FieldKind::Bool, Value::Flag(true)) => {
            out.push('.');
            out.push_str(field.name);
        }
        _ => {}
    }
}

fn write_element(
    out: &mut String,
    element: &ElementSpec,
    instruction: &Instruction,
) {
    match element.kind {
        ElementKind::AccessType { width, extension } => {
            let Some(width) = instruction.width_of(width) else {
                return;
            };
            let ext =
                extension.and_then(|field| instruction.extension_of(field));
            if extension.is_some() && ext.is_none() {
                return;
            }
            out.push(if ext == Some(Extension::Sign) {
                's'
            } else {
                'u'
            });
            let _ = write!(out, "{}", width.bits());
        }
        ElementKind::Address {
            space,
            base,
            offset,
        } => {
            let (Some(space), Some(base), Some(offset)) = (
                instruction.space_of(space),
                instruction.gpr_of(base),
                instruction.offset_of(offset),
            ) else {
                return;
            };
            let _ = write!(out, "{}[r{base}", space.name());
            match offset.signum() {
                0 => {}
                1 => {
                    let _ = write!(out, "+{offset}");
                }
                _ => {
                    let _ = write!(out, "-{}", offset.unsigned_abs());
                }
            }
            out.push(']');
        }
    }
}

fn write_operand(out: &mut String, value: Value) {
    match value {
        Value::Type(kind) => out.push_str(kind.name()),
        Value::Rounding(mode) => out.push_str(mode.name()),
        Value::Flag(true) => out.push_str("true"),
        Value::Flag(false) => out.push_str("false"),
        Value::Gpr(index) => {
            let _ = write!(out, "r{index}");
        }
        Value::Predicate(index) => write_predicate(out, index),
        Value::Immediate(imm) => {
            let _ = write!(out, "0x{imm:08x}");
        }
        Value::Offset(offset) => {
            if offset > 0 {
                let _ = write!(out, "+{offset}");
            } else {
                let _ = write!(out, "{offset}");
            }
        }
        Value::Condition(_)
        | Value::Space(_)
        | Value::Width(_)
        | Value::Cache(_)
        | Value::Extension(_) => {}
    }
}

fn write_predicate(out: &mut String, index: usize) {
    if index == PREDICATE_TRUE {
        out.push_str("pt");
    } else {
        let _ = write!(out, "p{index}");
    }
}

fn resolve_target(idx: usize, offset: i32, len: usize) -> Option<usize> {
    let target = i128::try_from(idx).ok()? + i128::from(offset);
    if target < 0 {
        return None;
    }
    let target_usize = usize::try_from(target).ok()?;
    (target_usize < len).then_some(target_usize)
}
