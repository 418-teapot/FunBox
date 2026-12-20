//! Semantic validation and ISA matching driven by [`isa::SyntaxSpec`].

use std::cmp::Ordering;

use isa::{
    AccessWidth, AddressSpace, CachePolicy, Condition, ElementKind,
    ElementSpec, Extension, FieldKind, FieldSpec, GPR_COUNT, Instruction,
    InstructionSpec, Operation, PREDICATE_TRUE, RoundingMode, SemanticInst,
    SlotSpec, Type, Value, WordBuilder, is_reserved_gpr_name,
    is_reserved_predicate_name, is_reserved_register_name, offset_bounds,
};

use crate::ast::{
    AddressAst, InstAst, Item, LabelDef, OperandAst, Program, TypeExpr,
};
use crate::error::{SourceError, SourceErrorKind};
use crate::parser::is_label_name;
use crate::span::{Span, Spanned};

/// A semantically checked program item ready for lowering.
#[derive(Debug)]
pub enum CheckedItem {
    /// A standalone label definition.
    Label(LabelDef),
    /// A validated instruction with optional unresolved branch target.
    Inst(Box<CheckedInst>),
}

/// A semantically checked instruction ready for two-pass label lowering.
#[derive(Debug)]
pub struct CheckedInst {
    /// Encoded instruction word (with `0` placeholder for symbolic branch offsets).
    pub instruction: Instruction,
    /// Optional branch target label (`^name`) to resolve during lowering.
    pub branch_target: Option<Spanned<String>>,
    /// Source span of the instruction line.
    pub span: Span,
}

#[derive(Clone, Debug)]
struct SemaError {
    progress: usize,
    span: Span,
    kind: SourceErrorKind,
}

impl SemaError {
    const fn at(span: Span, kind: SourceErrorKind) -> Self {
        Self {
            progress: span.start,
            span,
            kind,
        }
    }

    const fn deferred(
        progress: usize,
        span: Span,
        kind: SourceErrorKind,
    ) -> Self {
        Self {
            progress,
            span,
            kind,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct ParsedCondition<'a> {
    span: Span,
    name: &'a str,
    is_float_name: bool,
}

#[derive(Clone, Copy, Debug)]
struct ParsedRounding {
    span: Span,
    mode: RoundingMode,
}

/// Validates `program` against the supplied `specs`.
///
/// # Errors
///
/// Returns a [`SourceError`] on the first semantic or encoding error.
pub fn check_program_with_specs(
    program: &Program,
    lines: &[&str],
    specs: &[&'static InstructionSpec],
) -> Result<Vec<CheckedItem>, SourceError> {
    let mut out = Vec::with_capacity(program.items.len());

    for item in &program.items {
        match item {
            Item::Label(label) => out.push(CheckedItem::Label(label.clone())),
            Item::Inst(inst) => {
                let line_text = lines
                    .get(inst.span.line.saturating_sub(1))
                    .copied()
                    .unwrap_or("");
                let checked = check_instruction(inst, line_text, specs)?;
                out.push(CheckedItem::Inst(Box::new(checked)));
            }
        }
    }

    Ok(out)
}

fn check_instruction(
    inst: &InstAst,
    line_text: &str,
    specs: &[&'static InstructionSpec],
) -> Result<CheckedInst, SourceError> {
    let candidates: Vec<&'static InstructionSpec> = specs
        .iter()
        .copied()
        .filter(|spec| spec.name == inst.mnemonic.value)
        .collect();

    if candidates.is_empty() {
        return Err(SourceError::new(
            inst.mnemonic.span,
            line_text,
            SourceErrorKind::UnknownInstruction(inst.mnemonic.value.clone()),
        ));
    }

    let (candidates, guard_val) = if let Some(guard) = &inst.guard {
        let guarded: Vec<&'static InstructionSpec> = candidates
            .into_iter()
            .filter(|spec| spec.format.syntax.guard.is_some())
            .collect();
        if guarded.is_empty() {
            return Err(SourceError::new(
                guard.span,
                line_text,
                SourceErrorKind::UnexpectedPredicate(
                    inst.mnemonic.value.clone(),
                ),
            ));
        }
        let pred = parse_predicate(&guard.pred.value, guard.pred.span)
            .map_err(|err| SourceError::new(err.span, line_text, err.kind))?;
        (guarded, Some((pred, guard.inverted)))
    } else {
        (candidates, None)
    };

    let mut best_error: Option<SemaError> = None;
    for spec in candidates {
        match match_candidate(spec, inst, guard_val, line_text) {
            Ok(checked) => return Ok(checked),
            Err(err) => {
                best_error = Some(match best_error {
                    None => err,
                    Some(cur) => pick_better_error(cur, err),
                });
            }
        }
    }

    let err = best_error.unwrap_or_else(|| {
        SemaError::at(
            inst.mnemonic.span,
            SourceErrorKind::UnknownInstruction(inst.mnemonic.value.clone()),
        )
    });
    Err(SourceError::new(err.span, line_text, err.kind))
}

fn match_candidate(
    spec: &'static InstructionSpec,
    inst: &InstAst,
    guard_val: Option<(usize, bool)>,
    line_text: &str,
) -> Result<CheckedInst, SemaError> {
    let syntax = spec.format.syntax;
    let mut builder = spec.builder();
    let mut branch_target = None;
    let mut seen_elements: Vec<(&'static str, Vec<(&'static str, Value)>)> =
        Vec::new();

    if let Some(guard_spec) = syntax.guard {
        let guard_span = inst.guard.as_ref().map_or(inst.span, |g| g.span);
        let (pred, inv) = guard_val.unwrap_or((PREDICATE_TRUE, false));
        builder = set_field(
            builder,
            guard_spec.pred,
            Value::Predicate(pred),
            guard_span,
        )?;
        if let Some(inv_field) = guard_spec.inverted {
            builder =
                set_field(builder, inv_field, Value::Flag(inv), guard_span)?;
        } else if inv {
            return Err(SemaError::at(
                guard_span,
                SourceErrorKind::UnexpectedPredicate(
                    inst.mnemonic.value.clone(),
                ),
            ));
        }
    }

    builder =
        match_lhs(spec, inst, builder, &mut seen_elements, &mut branch_target)?;

    let (builder_after_mods, parsed_cond, parsed_rounding) =
        match_modifiers(spec, inst, builder)?;
    builder = builder_after_mods;

    builder = match_operands(
        spec,
        inst,
        builder,
        &seen_elements,
        &mut branch_target,
        line_text,
    )?;

    let (builder, suffix_span) =
        match_suffix(spec, inst, builder, &mut branch_target, line_text)?;

    let instruction = builder.build().map_err(|error| {
        SemaError::at(inst.span, SourceErrorKind::Encoding(error))
    })?;

    validate_semantics(
        &instruction,
        suffix_span,
        inst.mnemonic.span,
        parsed_cond,
        parsed_rounding,
    )?;

    Ok(CheckedInst {
        instruction,
        branch_target,
        span: inst.span,
    })
}

fn match_lhs(
    spec: &'static InstructionSpec,
    inst: &InstAst,
    mut builder: WordBuilder,
    seen_elements: &mut Vec<(&'static str, Vec<(&'static str, Value)>)>,
    branch_target: &mut Option<Spanned<String>>,
) -> Result<WordBuilder, SemaError> {
    let expected = spec.format.syntax.lhs;
    if expected.is_empty() {
        if let Some(first) = inst.lhs.first() {
            return Err(SemaError::at(
                first.span(),
                SourceErrorKind::TrailingText("=".to_owned()),
            ));
        }
        return Ok(builder);
    }

    if inst.lhs.len() < expected.len() {
        let span = inst.lhs.last().map_or(inst.mnemonic.span, OperandAst::span);
        return Err(SemaError::at(span, SourceErrorKind::MissingOperand));
    }
    if inst.lhs.len() > expected.len() {
        let extra = &inst.lhs[expected.len()];
        return Err(SemaError::at(
            extra.span(),
            SourceErrorKind::TrailingText(
                "unexpected left-hand operand".to_owned(),
            ),
        ));
    }

    for (slot, operand) in expected.iter().copied().zip(&inst.lhs) {
        let (label_opt, vals) = eval_slot(spec, slot, operand, branch_target)?;
        if let Some(label) = label_opt {
            seen_elements.push((label, vals.clone()));
        }
        for (field_name, value) in vals {
            builder = set_field(builder, field_name, value, operand.span())?;
        }
    }

    Ok(builder)
}

type ModifiersOutcome<'a> = (
    WordBuilder,
    Option<ParsedCondition<'a>>,
    Option<ParsedRounding>,
);

fn match_modifiers<'a>(
    spec: &'static InstructionSpec,
    inst: &'a InstAst,
    mut builder: WordBuilder,
) -> Result<ModifiersOutcome<'a>, SemaError> {
    let mod_specs = spec.format.syntax.modifiers;
    let mut matched = vec![false; mod_specs.len()];
    let mut parsed_cond: Option<ParsedCondition<'a>> = None;
    let mut parsed_rounding: Option<ParsedRounding> = None;

    let has_cond_slot = mod_specs.iter().any(|m| {
        spec.field(m.field)
            .is_some_and(|f| f.kind == FieldKind::Condition)
    });

    for m in &inst.modifiers {
        let dot_span =
            Span::new(m.span.line, m.span.start.saturating_sub(1), m.span.end);

        let mut matched_idx = None;
        for (idx, mod_spec) in mod_specs.iter().enumerate() {
            let Some(field) = spec.field(mod_spec.field) else {
                continue;
            };
            if modifier_accepts(field, &m.value) {
                matched_idx = Some((idx, field));
                break;
            }
        }

        let Some((idx, field)) = matched_idx else {
            let cond_already_matched =
                mod_specs.iter().enumerate().any(|(i, ms)| {
                    matched[i]
                        && spec
                            .field(ms.field)
                            .is_some_and(|f| f.kind == FieldKind::Condition)
                });
            if has_cond_slot && !cond_already_matched {
                return Err(SemaError::at(
                    m.span,
                    SourceErrorKind::UnknownCondition(m.value.clone()),
                ));
            }
            return Err(SemaError::at(
                dot_span,
                SourceErrorKind::UnknownModifier(format!(".{}", m.value)),
            ));
        };

        if matched[idx] {
            return Err(SemaError::at(
                dot_span,
                SourceErrorKind::DuplicateModifier(format!(".{}", m.value)),
            ));
        }
        matched[idx] = true;

        let value = parse_modifier_value(
            spec.operation,
            field,
            m,
            &mut parsed_cond,
            &mut parsed_rounding,
        )?;
        builder = set_field(builder, field.name, value, m.span)?;
    }

    let mnemonic_end = Span::new(
        inst.mnemonic.span.line,
        inst.mnemonic.span.end,
        inst.mnemonic.span.end,
    );

    for (idx, mod_spec) in mod_specs.iter().enumerate() {
        if matched[idx] {
            continue;
        }
        let Some(field) = spec.field(mod_spec.field) else {
            continue;
        };
        if mod_spec.required {
            let msg = if field.kind == FieldKind::Condition {
                "\".\"".to_owned()
            } else {
                format!("a {} modifier", field.name)
            };
            return Err(SemaError::at(
                mnemonic_end,
                SourceErrorKind::Expected(msg),
            ));
        }
        let default_val =
            default_modifier_value(spec.operation, field, mnemonic_end)?;
        builder = set_field(builder, field.name, default_val, mnemonic_end)?;
    }

    Ok((builder, parsed_cond, parsed_rounding))
}

fn modifier_accepts(field: &FieldSpec, name: &str) -> bool {
    match field.kind {
        FieldKind::Rounding => RoundingMode::from_name(name)
            .is_some_and(|mode| mode != RoundingMode::None),
        FieldKind::Bool => name == field.name,
        FieldKind::Cache => CachePolicy::from_name(name).is_some(),
        FieldKind::Condition => {
            Condition::from_int_name(name).is_some()
                || Condition::from_float_name(name).is_some()
        }
        FieldKind::Type => Type::from_name(name).is_some(),
        FieldKind::Space => AddressSpace::from_name(name).is_some(),
        FieldKind::Opcode
        | FieldKind::Reserved
        | FieldKind::Gpr
        | FieldKind::Predicate
        | FieldKind::Immediate
        | FieldKind::Width
        | FieldKind::Extension
        | FieldKind::Offset => false,
    }
}

fn parse_modifier_value<'a>(
    operation: Operation,
    field: &FieldSpec,
    modifier: &'a Spanned<String>,
    parsed_cond: &mut Option<ParsedCondition<'a>>,
    parsed_rounding: &mut Option<ParsedRounding>,
) -> Result<Value, SemaError> {
    let name = modifier.value.as_str();
    match field.kind {
        FieldKind::Rounding => {
            let mode = RoundingMode::from_name(name).ok_or_else(|| {
                SemaError::at(
                    modifier.span,
                    SourceErrorKind::UnknownModifier(format!(".{name}")),
                )
            })?;
            *parsed_rounding = Some(ParsedRounding {
                span: modifier.span,
                mode,
            });
            Ok(Value::Rounding(mode))
        }
        FieldKind::Bool => Ok(Value::Flag(true)),
        FieldKind::Cache => {
            let policy = CachePolicy::from_name(name).ok_or_else(|| {
                SemaError::at(
                    modifier.span,
                    SourceErrorKind::UnknownModifier(format!(".{name}")),
                )
            })?;
            if !policy.supports(operation) {
                return Err(SemaError::at(
                    modifier.span,
                    SourceErrorKind::UnsupportedCache(name.to_owned()),
                ));
            }
            Ok(Value::Cache(policy))
        }
        FieldKind::Condition => {
            if let Some(cond) = Condition::from_int_name(name) {
                *parsed_cond = Some(ParsedCondition {
                    span: modifier.span,
                    name,
                    is_float_name: false,
                });
                return Ok(Value::Condition(cond));
            }
            if let Some(cond) = Condition::from_float_name(name) {
                *parsed_cond = Some(ParsedCondition {
                    span: modifier.span,
                    name,
                    is_float_name: true,
                });
                return Ok(Value::Condition(cond));
            }
            Err(SemaError::at(
                modifier.span,
                SourceErrorKind::UnknownCondition(name.to_owned()),
            ))
        }
        FieldKind::Type => {
            Type::from_name(name).map(Value::Type).ok_or_else(|| {
                SemaError::at(
                    modifier.span,
                    SourceErrorKind::UnknownType(name.to_owned()),
                )
            })
        }
        FieldKind::Space => {
            let space = AddressSpace::from_name(name).ok_or_else(|| {
                SemaError::at(
                    modifier.span,
                    SourceErrorKind::UnknownSpace(name.to_owned()),
                )
            })?;
            if !space.supports(operation) {
                return Err(SemaError::at(
                    modifier.span,
                    SourceErrorKind::UnsupportedSpace(name.to_owned()),
                ));
            }
            Ok(Value::Space(space))
        }
        FieldKind::Opcode
        | FieldKind::Reserved
        | FieldKind::Gpr
        | FieldKind::Predicate
        | FieldKind::Immediate
        | FieldKind::Width
        | FieldKind::Extension
        | FieldKind::Offset => Err(SemaError::at(
            modifier.span,
            SourceErrorKind::Expected("a modifier".to_owned()),
        )),
    }
}

fn default_modifier_value(
    operation: Operation,
    field: &FieldSpec,
    span: Span,
) -> Result<Value, SemaError> {
    match field.kind {
        FieldKind::Rounding => Ok(Value::Rounding(RoundingMode::None)),
        FieldKind::Bool => Ok(Value::Flag(false)),
        FieldKind::Cache => CachePolicy::default_for(operation)
            .map(Value::Cache)
            .ok_or_else(|| {
                SemaError::at(
                    span,
                    SourceErrorKind::Expected("a cache policy".to_owned()),
                )
            }),
        _ => Err(SemaError::at(
            span,
            SourceErrorKind::Expected("a modifier".to_owned()),
        )),
    }
}

fn match_operands(
    spec: &'static InstructionSpec,
    inst: &InstAst,
    mut builder: WordBuilder,
    seen_elements: &[(&'static str, Vec<(&'static str, Value)>)],
    branch_target: &mut Option<Spanned<String>>,
    line_text: &str,
) -> Result<WordBuilder, SemaError> {
    let expected = spec.format.syntax.operands;
    let code_eol = line_text
        .split_once('#')
        .map_or(line_text, |(code, _)| code)
        .trim_end_matches([' ', '\t'])
        .len();
    let eol_span = Span::new(inst.span.line, code_eol, code_eol);

    for (idx, slot) in expected.iter().copied().enumerate() {
        let Some(operand) = inst.operands.get(idx) else {
            return Err(SemaError::at(
                eol_span,
                SourceErrorKind::MissingOperand,
            ));
        };
        let (label_opt, vals) = eval_slot(spec, slot, operand, branch_target)?;
        if let Some(label) = label_opt
            && let Some((_, prev_vals)) = seen_elements
                .iter()
                .find(|(seen_lbl, _)| *seen_lbl == label)
        {
            if vals != *prev_vals {
                return Err(SemaError::at(
                    operand.span(),
                    SourceErrorKind::MismatchedOperand(label.to_owned()),
                ));
            }
            continue;
        }
        for (field_name, value) in vals {
            builder = set_field(builder, field_name, value, operand.span())?;
        }
    }

    if inst.operands.len() > expected.len() {
        let extra = &inst.operands[expected.len()];
        let code_text = line_text
            .split_once('#')
            .map_or(line_text, |(code, _)| code);
        let rest = code_text
            .get(extra.span().start..)
            .unwrap_or("")
            .trim_end_matches([' ', '\t']);
        return Err(SemaError::at(
            extra.span(),
            SourceErrorKind::TrailingText(rest.to_owned()),
        ));
    }

    Ok(builder)
}

fn match_suffix(
    spec: &'static InstructionSpec,
    inst: &InstAst,
    mut builder: WordBuilder,
    branch_target: &mut Option<Spanned<String>>,
    line_text: &str,
) -> Result<(WordBuilder, Option<Span>), SemaError> {
    let Some(suffix_slot) = spec.format.syntax.suffix else {
        if let Some(ty) = &inst.ty {
            let ty_span = ty.span();
            let code_text =
                line_text.split_once('#').map_or(line_text, |(c, _)| c);
            let colon_pos = code_text
                .get(..ty_span.start)
                .and_then(|prefix| prefix.rfind(':'))
                .unwrap_or(ty_span.start);
            let rest = code_text
                .get(colon_pos..)
                .unwrap_or("")
                .trim_end_matches([' ', '\t']);
            return Err(SemaError::at(
                Span::new(ty_span.line, colon_pos, ty_span.end),
                SourceErrorKind::TrailingText(rest.to_owned()),
            ));
        }
        return Ok((builder, None));
    };

    let Some(ty) = &inst.ty else {
        let code_eol = line_text
            .split_once('#')
            .map_or(line_text, |(c, _)| c)
            .trim_end_matches([' ', '\t'])
            .len();
        return Err(SemaError::at(
            Span::new(inst.span.line, code_eol, code_eol),
            SourceErrorKind::Expected("\":\"".to_owned()),
        ));
    };

    let TypeExpr::Named(ty_name) = ty else {
        return Err(SemaError::at(
            ty.span(),
            SourceErrorKind::UnsupportedType("non-scalar type".to_owned()),
        ));
    };

    let ty_operand = OperandAst::Atom(ty_name.clone());
    let (_, vals) = eval_slot(spec, suffix_slot, &ty_operand, branch_target)?;
    for (field_name, value) in vals {
        builder = set_field(builder, field_name, value, ty.span())?;
    }

    Ok((builder, Some(ty.span())))
}

type FieldValues = Vec<(&'static str, Value)>;

fn eval_slot(
    spec: &'static InstructionSpec,
    slot: SlotSpec,
    operand: &OperandAst,
    branch_target: &mut Option<Spanned<String>>,
) -> Result<(Option<&'static str>, FieldValues), SemaError> {
    match slot {
        SlotSpec::Field(field_name) => {
            let field = spec.field(field_name).ok_or_else(|| {
                SemaError::at(
                    operand.span(),
                    SourceErrorKind::Encoding(isa::Error::UnknownField(
                        field_name.to_owned(),
                    )),
                )
            })?;
            let val = eval_field_operand(spec, field, operand, branch_target)?;
            Ok((None, vec![(field.name, val)]))
        }
        SlotSpec::Element(label) => {
            let element = spec
                .format
                .elements
                .iter()
                .find(|el| el.label == label)
                .ok_or_else(|| {
                    SemaError::at(
                        operand.span(),
                        SourceErrorKind::Expected(format!("element {label}")),
                    )
                })?;
            let vals = eval_element_operand(spec, element, operand)?;
            Ok((Some(element.label), vals))
        }
    }
}

fn eval_field_operand(
    spec: &'static InstructionSpec,
    field: &FieldSpec,
    operand: &OperandAst,
    branch_target: &mut Option<Spanned<String>>,
) -> Result<Value, SemaError> {
    if spec.operation == Operation::Br && field.kind == FieldKind::Offset {
        return match operand {
            OperandAst::Label(lbl) => {
                if !is_label_name(&lbl.value) {
                    return Err(SemaError::at(
                        lbl.span,
                        SourceErrorKind::InvalidLabel(format!(
                            "^{}",
                            lbl.value
                        )),
                    ));
                }
                *branch_target = Some(lbl.clone());
                Ok(Value::Offset(0))
            }
            OperandAst::Atom(atom) => Err(SemaError::at(
                atom.span,
                SourceErrorKind::InvalidLabel(atom.value.clone()),
            )),
            OperandAst::Addr(addr) => Err(SemaError::at(
                addr.span,
                SourceErrorKind::InvalidLabel(addr.space.value.clone()),
            )),
        };
    }

    let OperandAst::Atom(atom) = operand else {
        return Err(SemaError::at(
            operand.span(),
            SourceErrorKind::Expected("an operand".to_owned()),
        ));
    };

    match field.kind {
        FieldKind::Gpr => parse_gpr(&atom.value, atom.span).map(Value::Gpr),
        FieldKind::Predicate => {
            parse_predicate(&atom.value, atom.span).map(Value::Predicate)
        }
        FieldKind::Immediate => {
            parse_immediate(&atom.value, atom.span).map(Value::Immediate)
        }
        FieldKind::Type => Type::from_name(&atom.value)
            .map(Value::Type)
            .ok_or_else(|| {
                SemaError::at(
                    atom.span,
                    SourceErrorKind::UnknownType(atom.value.clone()),
                )
            }),
        FieldKind::Rounding => RoundingMode::from_name(&atom.value)
            .map(Value::Rounding)
            .ok_or_else(|| {
                SemaError::at(
                    atom.span,
                    SourceErrorKind::UnknownModifier(atom.value.clone()),
                )
            }),
        FieldKind::Bool => match atom.value.as_str() {
            "true" => Ok(Value::Flag(true)),
            "false" => Ok(Value::Flag(false)),
            _ => Err(SemaError::at(
                atom.span,
                SourceErrorKind::Expected("\"true\" or \"false\"".to_owned()),
            )),
        },
        FieldKind::Opcode
        | FieldKind::Reserved
        | FieldKind::Condition
        | FieldKind::Space
        | FieldKind::Width
        | FieldKind::Cache
        | FieldKind::Extension
        | FieldKind::Offset => Err(SemaError::at(
            atom.span,
            SourceErrorKind::Expected("an operand".to_owned()),
        )),
    }
}

fn eval_element_operand(
    spec: &'static InstructionSpec,
    element: &ElementSpec,
    operand: &OperandAst,
) -> Result<FieldValues, SemaError> {
    match element.kind {
        ElementKind::AccessType { width, extension } => {
            let OperandAst::Atom(atom) = operand else {
                return Err(SemaError::at(
                    operand.span(),
                    SourceErrorKind::Expected("a type name".to_owned()),
                ));
            };
            let (width_val, ext_val) =
                parse_access_type(&atom.value, atom.span)?;
            let mut vals = vec![(width, Value::Width(width_val))];
            if let Some(ext_field) = extension {
                vals.push((ext_field, Value::Extension(ext_val)));
            }
            Ok(vals)
        }
        ElementKind::Address {
            space,
            base,
            offset,
        } => {
            let addr = match operand {
                OperandAst::Addr(addr) => addr,
                OperandAst::Atom(atom) => {
                    parse_space(&atom.value, atom.span, spec.operation)?;
                    return Err(SemaError::at(
                        atom.span,
                        SourceErrorKind::Expected("\"[\"".to_owned()),
                    ));
                }
                OperandAst::Label(lbl) => {
                    return Err(SemaError::at(
                        lbl.span,
                        SourceErrorKind::Expected(
                            "an address space".to_owned(),
                        ),
                    ));
                }
            };
            let offset_bits = spec.field(offset).map_or(0, FieldSpec::width);
            let (space_val, base_val, offset_val) =
                eval_address(addr, spec.operation, offset_bits)?;
            Ok(vec![
                (space, Value::Space(space_val)),
                (base, Value::Gpr(base_val)),
                (offset, Value::Offset(offset_val)),
            ])
        }
    }
}

fn eval_address(
    addr: &AddressAst,
    operation: Operation,
    offset_bits: u32,
) -> Result<(AddressSpace, usize, i32), SemaError> {
    let space = parse_space(&addr.space.value, addr.space.span, operation)?;
    let base = parse_gpr(&addr.base.value, addr.base.span)?;
    let offset = if let Some(off) = &addr.offset {
        parse_offset(&off.value, off.span, offset_bits)?
    } else {
        0
    };
    Ok((space, base, offset))
}

fn parse_space(
    name: &str,
    span: Span,
    operation: Operation,
) -> Result<AddressSpace, SemaError> {
    let space = AddressSpace::from_name(name).ok_or_else(|| {
        SemaError::at(span, SourceErrorKind::UnknownSpace(name.to_owned()))
    })?;
    if !space.supports(operation) {
        return Err(SemaError::at(
            span,
            SourceErrorKind::UnsupportedSpace(name.to_owned()),
        ));
    }
    Ok(space)
}

fn parse_access_type(
    name: &str,
    span: Span,
) -> Result<(AccessWidth, Extension), SemaError> {
    let kind = Type::from_name(name).ok_or_else(|| {
        SemaError::at(span, SourceErrorKind::UnknownType(name.to_owned()))
    })?;
    let width = AccessWidth::from_bits(kind.width()).ok_or_else(|| {
        SemaError::at(span, SourceErrorKind::UnsupportedType(name.to_owned()))
    })?;
    let ext = if kind.signedness() == Some(true) {
        Extension::Sign
    } else {
        Extension::Zero
    };
    Ok((width, ext))
}

fn parse_gpr(token: &str, span: Span) -> Result<usize, SemaError> {
    if !is_reserved_gpr_name(token) {
        return Err(SemaError::at(
            span,
            SourceErrorKind::InvalidRegister(token.to_owned()),
        ));
    }
    token
        .strip_prefix('r')
        .and_then(|digits| digits.parse::<usize>().ok())
        .filter(|index| *index < GPR_COUNT)
        .ok_or_else(|| {
            SemaError::at(
                span,
                SourceErrorKind::RegisterOutOfRange(token.to_owned()),
            )
        })
}

fn parse_predicate(token: &str, span: Span) -> Result<usize, SemaError> {
    if !is_reserved_predicate_name(token) {
        return Err(SemaError::at(
            span,
            SourceErrorKind::InvalidRegister(token.to_owned()),
        ));
    }
    if token == "pt" {
        return Ok(PREDICATE_TRUE);
    }
    token
        .strip_prefix('p')
        .and_then(|digits| digits.parse::<usize>().ok())
        .filter(|index| *index < PREDICATE_TRUE)
        .ok_or_else(|| {
            SemaError::at(
                span,
                SourceErrorKind::RegisterOutOfRange(token.to_owned()),
            )
        })
}

fn parse_immediate(token: &str, span: Span) -> Result<u32, SemaError> {
    if let Some(digits) = token.strip_prefix("0x") {
        let hex_ok = !digits.is_empty()
            && digits.bytes().all(|byte| byte.is_ascii_hexdigit());
        if !hex_ok {
            return Err(SemaError::at(
                span,
                SourceErrorKind::InvalidImmediate(token.to_owned()),
            ));
        }
        return u32::from_str_radix(digits, 16).map_err(|_| {
            SemaError::at(
                span,
                SourceErrorKind::ImmediateOutOfRange(token.to_owned()),
            )
        });
    }

    let (negative, digits) = token
        .strip_prefix('-')
        .map_or((false, token), |rest| (true, rest));
    let dec_ok =
        !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
    if !dec_ok {
        return Err(SemaError::at(
            span,
            SourceErrorKind::InvalidImmediate(token.to_owned()),
        ));
    }
    let magnitude = digits.parse::<u32>().map_err(|_| {
        SemaError::at(
            span,
            SourceErrorKind::ImmediateOutOfRange(token.to_owned()),
        )
    })?;
    if !negative {
        return Ok(magnitude);
    }
    if magnitude > i32::MIN.unsigned_abs() {
        return Err(SemaError::at(
            span,
            SourceErrorKind::ImmediateOutOfRange(token.to_owned()),
        ));
    }
    Ok(0_u32.wrapping_sub(magnitude))
}

fn parse_offset(text: &str, span: Span, bits: u32) -> Result<i32, SemaError> {
    let mut chars = text.chars();
    let sign = chars.next().unwrap_or('+');
    let token = chars.as_str();

    let invalid =
        || SemaError::at(span, SourceErrorKind::InvalidOffset(text.to_owned()));
    let Some((min, max)) = offset_bounds(bits) else {
        return Err(invalid());
    };
    let out_of_range = || {
        SemaError::at(
            span,
            SourceErrorKind::OffsetOutOfRange {
                text: text.to_owned(),
                min,
                max,
            },
        )
    };

    let magnitude = if let Some(digits) = token.strip_prefix("0x") {
        let hex_ok = !digits.is_empty()
            && digits.bytes().all(|byte| byte.is_ascii_hexdigit());
        if !hex_ok {
            return Err(invalid());
        }
        u64::from_str_radix(digits, 16).map_err(|_| out_of_range())?
    } else {
        let dec_ok = !token.is_empty()
            && token.bytes().all(|byte| byte.is_ascii_digit());
        if !dec_ok {
            return Err(invalid());
        }
        token.parse::<u64>().map_err(|_| out_of_range())?
    };

    if sign == '-' {
        if magnitude > u64::from(min.unsigned_abs()) {
            return Err(out_of_range());
        }
        if magnitude == u64::from(i32::MIN.unsigned_abs()) {
            return Ok(i32::MIN);
        }
        let positive = i32::try_from(magnitude).map_err(|_| out_of_range())?;
        return Ok(-positive);
    }

    let value = i32::try_from(magnitude).map_err(|_| out_of_range())?;
    if value > max {
        return Err(out_of_range());
    }
    Ok(value)
}

fn validate_semantics(
    instruction: &Instruction,
    suffix_span: Option<Span>,
    mnemonic_span: Span,
    parsed_cond: Option<ParsedCondition<'_>>,
    parsed_rounding: Option<ParsedRounding>,
) -> Result<(), SemaError> {
    let Some(ty_span) = suffix_span else {
        return Ok(());
    };
    let Ok(semantic) = instruction.semantic() else {
        return Ok(());
    };

    match semantic {
        SemanticInst::Add { ty, .. } => {
            if !ty.is_integer() && !ty.is_float() {
                return Err(SemaError::at(
                    ty_span,
                    SourceErrorKind::UnsupportedType(ty.name().to_owned()),
                ));
            }
            if ty.is_integer()
                && let Some(rounding) = parsed_rounding
                && rounding.mode != RoundingMode::None
            {
                return Err(SemaError::deferred(
                    ty_span.start,
                    rounding.span,
                    SourceErrorKind::UnsupportedRounding(
                        rounding.mode.name().to_owned(),
                    ),
                ));
            }
            if ty.is_float() && parsed_rounding.is_none() {
                let expected_span = Span::new(
                    mnemonic_span.line,
                    mnemonic_span.end,
                    mnemonic_span.end,
                );
                return Err(SemaError::deferred(
                    ty_span.start,
                    expected_span,
                    SourceErrorKind::Expected("a rounding mode".to_owned()),
                ));
            }
        }
        SemanticInst::Cmp { ty, .. } => {
            if !ty.is_integer() && !ty.is_float() {
                return Err(SemaError::at(
                    ty_span,
                    SourceErrorKind::UnsupportedType(ty.name().to_owned()),
                ));
            }
            if let Some(cond) = parsed_cond {
                let valid = if ty.is_integer() {
                    !cond.is_float_name
                } else {
                    ty.is_float() && cond.is_float_name
                };
                if !valid {
                    return Err(SemaError::deferred(
                        ty_span.start,
                        cond.span,
                        SourceErrorKind::UnsupportedCondition(
                            cond.name.to_owned(),
                        ),
                    ));
                }
            }
        }
        SemanticInst::Load { .. }
        | SemanticInst::Store { .. }
        | SemanticInst::Br { .. }
        | SemanticInst::Exit => {}
    }

    Ok(())
}

fn set_field(
    builder: WordBuilder,
    name: &str,
    value: Value,
    span: Span,
) -> Result<WordBuilder, SemaError> {
    builder
        .set(name, value)
        .map_err(|error| SemaError::at(span, SourceErrorKind::Encoding(error)))
}

fn pick_better_error(current: SemaError, candidate: SemaError) -> SemaError {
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
        ) => !is_reserved_register_name(token),
        (
            SourceErrorKind::InvalidImmediate(_)
            | SourceErrorKind::InvalidOffset(_),
            SourceErrorKind::InvalidRegister(token),
        ) => is_reserved_register_name(token),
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
