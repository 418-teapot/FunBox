use crate::instruction::format::fits;
use crate::test::{PREDICATED, TestResult};
use crate::value::offset_bounds;
use crate::{
    AccessWidth, AddressSpace, CachePolicy, Condition, ElementKind,
    ElementSpec, Extension, FieldKind, FieldSpec, FormatSpec, GuardSpec,
    INSTRUCTIONS, ModifierSpec, RoundingMode, SlotSpec, SyntaxSpec, Type,
};

fn formats() -> Vec<&'static FormatSpec> {
    let mut formats: Vec<&'static FormatSpec> = Vec::new();

    for spec in INSTRUCTIONS.iter().copied() {
        if !formats
            .iter()
            .any(|format| std::ptr::eq(*format, spec.format))
        {
            formats.push(spec.format);
        }
    }

    formats
}

fn check_slot(
    format: &FormatSpec,
    slot: SlotSpec,
    element_fields: &[&'static str],
    seen_fields: &mut Vec<&'static str>,
    seen_elements: &mut Vec<&'static str>,
    allow_shared_element: bool,
) -> Result<(), String> {
    match slot {
        SlotSpec::Field(name) => {
            let Some(field) =
                format.fields.iter().find(|field| field.name == name)
            else {
                return Err(format!(
                    "format {:?} syntax references unknown field {name:?}",
                    format.name
                ));
            };
            if !field.needs_value() {
                return Err(format!(
                    "format {:?} syntax references non-operand field {name:?}",
                    format.name
                ));
            }
            if element_fields.contains(&name) {
                return Err(format!(
                    "format {:?} syntax references element field {name:?} directly",
                    format.name
                ));
            }
            if seen_fields.contains(&name) {
                return Err(format!(
                    "format {:?} syntax references field {name:?} twice",
                    format.name
                ));
            }
            seen_fields.push(name);
        }
        SlotSpec::Element(label) => {
            let Some(element) =
                format.elements.iter().find(|el| el.label == label)
            else {
                return Err(format!(
                    "format {:?} syntax references unknown element {label:?}",
                    format.name
                ));
            };
            let already_seen = seen_elements.contains(&label);
            if already_seen && !allow_shared_element {
                return Err(format!(
                    "format {:?} syntax references element {label:?} twice",
                    format.name
                ));
            }
            if !already_seen {
                seen_elements.push(label);
                for (field_name, expected_kind) in element.kind.fields() {
                    let Some(field) = format
                        .fields
                        .iter()
                        .find(|field| field.name == field_name)
                    else {
                        return Err(format!(
                            "element {label:?} of {:?} names unknown field {field_name:?}",
                            format.name
                        ));
                    };
                    if field.kind != expected_kind {
                        return Err(format!(
                            "element {label:?} of {:?} expects {field_name:?} to carry \
                             {expected_kind:?}, not {:?}",
                            format.name, field.kind
                        ));
                    }
                    if expected_kind == FieldKind::Offset
                        && offset_bounds(field.width()).is_none()
                    {
                        return Err(format!(
                            "offset field {field_name:?} of {:?} has invalid width {}",
                            format.name,
                            field.width()
                        ));
                    }
                    if seen_fields.contains(&field_name) {
                        return Err(format!(
                            "format {:?} fills field {field_name:?} twice",
                            format.name
                        ));
                    }
                    seen_fields.push(field_name);
                }
            }
        }
    }

    Ok(())
}

fn check_guard(
    format: &FormatSpec,
    guard: GuardSpec,
    seen_fields: &mut Vec<&'static str>,
) -> Result<(), String> {
    let Some(pred) =
        format.fields.iter().find(|field| field.name == guard.pred)
    else {
        return Err(format!(
            "format {:?} guard names unknown field {:?}",
            format.name, guard.pred
        ));
    };
    if pred.kind != FieldKind::Predicate {
        return Err(format!(
            "format {:?} guard {:?} must be Predicate, not {:?}",
            format.name, guard.pred, pred.kind
        ));
    }
    seen_fields.push(guard.pred);

    if let Some(inv_name) = guard.inverted {
        let Some(inv) =
            format.fields.iter().find(|field| field.name == inv_name)
        else {
            return Err(format!(
                "format {:?} guard names unknown inversion field {inv_name:?}",
                format.name
            ));
        };
        if inv.kind != FieldKind::Bool {
            return Err(format!(
                "format {:?} guard inversion {inv_name:?} must be Bool, not {:?}",
                format.name, inv.kind
            ));
        }
        if seen_fields.contains(&inv_name) {
            return Err(format!(
                "format {:?} fills field {inv_name:?} twice",
                format.name
            ));
        }
        seen_fields.push(inv_name);
    }

    Ok(())
}

fn assert_syntax(format: &FormatSpec) -> Result<(), String> {
    let syntax = format.syntax;
    let element_fields: Vec<&'static str> = format
        .elements
        .iter()
        .flat_map(|el| el.kind.fields().into_iter().map(|(name, _)| name))
        .collect();

    let mut seen_fields: Vec<&'static str> = Vec::new();
    let mut seen_elements: Vec<&'static str> = Vec::new();

    if let Some(guard) = syntax.guard {
        check_guard(format, guard, &mut seen_fields)?;
    }

    let mut lhs_elements: Vec<&'static str> = Vec::new();
    for slot in syntax.lhs.iter().copied() {
        check_slot(
            format,
            slot,
            &element_fields,
            &mut seen_fields,
            &mut seen_elements,
            false,
        )?;
        if let SlotSpec::Element(label) = slot {
            lhs_elements.push(label);
        }
    }

    for modifier in syntax.modifiers {
        check_slot(
            format,
            SlotSpec::Field(modifier.field),
            &element_fields,
            &mut seen_fields,
            &mut seen_elements,
            false,
        )?;
    }

    let mut rhs_elements: Vec<&'static str> = Vec::new();
    for slot in syntax.operands.iter().copied() {
        let allow_shared = match slot {
            SlotSpec::Element(label) => {
                lhs_elements.contains(&label) && !rhs_elements.contains(&label)
            }
            SlotSpec::Field(_) => false,
        };
        check_slot(
            format,
            slot,
            &element_fields,
            &mut seen_fields,
            &mut seen_elements,
            allow_shared,
        )?;
        if let SlotSpec::Element(label) = slot {
            rhs_elements.push(label);
        }
    }

    if let Some(suffix) = syntax.suffix {
        check_slot(
            format,
            suffix,
            &element_fields,
            &mut seen_fields,
            &mut seen_elements,
            false,
        )?;
    }

    for element in format.elements {
        if !seen_elements.contains(&element.label) {
            return Err(format!(
                "format {:?} leaves element {:?} out of syntax",
                format.name, element.label
            ));
        }
    }

    for field in format.fields {
        if field.needs_value() && !seen_fields.contains(&field.name) {
            return Err(format!(
                "format {:?} leaves operand field {:?} out of syntax",
                format.name, field.name
            ));
        }
    }

    Ok(())
}

fn assert_coverage(
    format: &FormatSpec,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut owners = vec![0_usize; usize::try_from(u64::BITS)?];

    for field in format.fields {
        assert!(
            field.msb >= field.lsb,
            "{} has reversed bits {}..={}",
            field.name,
            field.lsb,
            field.msb
        );
        assert!(
            field.msb < u64::BITS,
            "{} ends at bit {}, past the word",
            field.name,
            field.msb
        );

        for bit in field.lsb..=field.msb {
            owners[usize::try_from(bit)?] += 1;
        }
    }

    let uncovered = owners.iter().filter(|count| **count == 0).count();
    let shared = owners.iter().filter(|count| **count > 1).count();

    assert_eq!(
        (uncovered, shared),
        (0, 0),
        "the format {:?} leaves {uncovered} bits uncovered and shares {shared}",
        format.name
    );

    Ok(())
}

fn assert_codes(format: &FormatSpec) -> Result<(), String> {
    for field in format.fields {
        let codes: Vec<u64> = match field.kind {
            FieldKind::Type => {
                Type::ALL.iter().copied().map(Type::code).collect()
            }
            FieldKind::Rounding => RoundingMode::ALL
                .iter()
                .copied()
                .map(RoundingMode::code)
                .collect(),
            FieldKind::Condition => Condition::ALL
                .iter()
                .copied()
                .map(Condition::code)
                .collect(),
            FieldKind::Space => AddressSpace::ALL
                .iter()
                .copied()
                .map(AddressSpace::code)
                .collect(),
            FieldKind::Width => AccessWidth::ALL
                .iter()
                .copied()
                .map(AccessWidth::code)
                .collect(),
            FieldKind::Cache => CachePolicy::ALL
                .iter()
                .copied()
                .map(CachePolicy::code)
                .collect(),
            FieldKind::Extension => Extension::ALL
                .iter()
                .copied()
                .map(Extension::code)
                .collect(),
            FieldKind::Offset => {
                if offset_bounds(field.width()).is_none() {
                    return Err(format!(
                        "the offset field {} of {:?} has invalid width {}",
                        field.name,
                        format.name,
                        field.width()
                    ));
                }
                continue;
            }
            FieldKind::Opcode
            | FieldKind::Bool
            | FieldKind::Reserved
            | FieldKind::Gpr
            | FieldKind::Predicate
            | FieldKind::Immediate => continue,
        };

        for code in codes {
            if !fits(code, field.width()) {
                return Err(format!(
                    "the field {} of {:?} is {} bits wide and cannot store \
                     the code {code}",
                    field.name,
                    format.name,
                    field.width()
                ));
            }
        }
    }

    Ok(())
}

#[test]
fn every_format_has_valid_syntax_and_covers_the_word() -> TestResult {
    let formats = formats();

    assert!(!formats.is_empty(), "the ISA has no format");

    for format in formats {
        assert_syntax(format)?;
        assert_coverage(format)?;
        assert_codes(format)?;
    }

    Ok(())
}

#[test]
fn a_predicate_field_is_an_operand() {
    assert!(PREDICATED.fields[1].needs_value(), "pd carries an operand");
}

#[test]
fn shared_element_in_lhs_and_operands_is_allowed_for_rmw_formats() -> TestResult
{
    static RMW_ATOMIC: FormatSpec = FormatSpec {
        name: "RmwAtomic",
        syntax: SyntaxSpec {
            guard: Some(GuardSpec {
                pred: "pred",
                inverted: Some("pred_inv"),
            }),
            lhs: &[SlotSpec::Field("rd"), SlotSpec::Element("address")],
            modifiers: &[ModifierSpec {
                field: "cache",
                required: false,
            }],
            operands: &[SlotSpec::Element("address"), SlotSpec::Field("rs")],
            suffix: Some(SlotSpec::Field("type")),
        },
        fields: &[
            FieldSpec {
                name: "opcode",
                msb: 63,
                lsb: 55,
                kind: FieldKind::Opcode,
            },
            FieldSpec {
                name: "space",
                msb: 54,
                lsb: 52,
                kind: FieldKind::Space,
            },
            FieldSpec {
                name: "type",
                msb: 51,
                lsb: 47,
                kind: FieldKind::Type,
            },
            FieldSpec {
                name: "cache",
                msb: 46,
                lsb: 44,
                kind: FieldKind::Cache,
            },
            FieldSpec {
                name: "pred",
                msb: 43,
                lsb: 41,
                kind: FieldKind::Predicate,
            },
            FieldSpec {
                name: "rd",
                msb: 40,
                lsb: 35,
                kind: FieldKind::Gpr,
            },
            FieldSpec {
                name: "base",
                msb: 34,
                lsb: 29,
                kind: FieldKind::Gpr,
            },
            FieldSpec {
                name: "rs",
                msb: 28,
                lsb: 23,
                kind: FieldKind::Gpr,
            },
            FieldSpec {
                name: "pred_inv",
                msb: 22,
                lsb: 22,
                kind: FieldKind::Bool,
            },
            FieldSpec {
                name: "offset",
                msb: 21,
                lsb: 0,
                kind: FieldKind::Offset,
            },
        ],
        elements: &[ElementSpec {
            label: "address",
            kind: ElementKind::Address {
                space: "space",
                base: "base",
                offset: "offset",
            },
        }],
    };

    assert_syntax(&RMW_ATOMIC)?;
    assert_eq!(
        RMW_ATOMIC.syntax.render_signature("atomic.add"),
        "[@[!]{pred}] {rd}, {address} = atomic.add[.{cache}] {address}, {rs} : {type}"
    );

    Ok(())
}
