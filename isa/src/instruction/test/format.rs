use crate::instruction::format::fits;
use crate::test::{PREDICATED, TestResult};
use crate::value::offset_bounds;
use crate::{
    AccessWidth, AddressSpace, CachePolicy, Condition, Extension, FieldKind,
    FormatSpec, INSTRUCTIONS, RoundingMode, Type,
};

const NAME: &str = "{name}";

fn placeholders(assembly: &str) -> Result<Vec<&str>, String> {
    let mut labels = Vec::new();
    let mut rest = assembly;

    while let Some((_, after)) = rest.split_once('{') {
        let Some((label, tail)) = after.split_once('}') else {
            return Err(format!("unclosed placeholder in {assembly:?}"));
        };

        labels.push(label);
        rest = tail;
    }

    Ok(labels)
}

/// The formats the instructions of the ISA bind, each once.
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

/// Asserts that the template of `format` fills in every placeholder with one
/// field or one element, and each of them at most once.
fn assert_template(format: &FormatSpec) -> Result<(), String> {
    if !format.assembly.contains(NAME) {
        return Err(format!("{:?} does not assemble {NAME}", format.assembly));
    }

    let mut seen: Vec<&str> = Vec::new();

    for label in placeholders(format.assembly)? {
        let known = format.fields.iter().any(|field| field.name == label)
            || format.elements.iter().any(|element| element.label == label);

        if label != "name" && !known {
            return Err(format!(
                "{:?} assembles the unknown placeholder {{{label}}}",
                format.assembly
            ));
        }

        // The word stores one value per field, so a template that names a
        // field twice could not fill it in.
        if label != "name" {
            if seen.contains(&label) {
                return Err(format!(
                    "{:?} assembles the placeholder {{{label}}} twice",
                    format.assembly
                ));
            }

            seen.push(label);
        }
    }

    Ok(())
}

/// Asserts that the fields of `format` cover every bit of the word once.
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
        "the template {:?} leaves {uncovered} bits uncovered and shares \
         {shared}",
        format.assembly
    );

    Ok(())
}

/// Asserts that each field of `format` can store every code of its kind.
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
                        format.assembly,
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
                    format.assembly,
                    field.width()
                ));
            }
        }
    }

    Ok(())
}

#[test]
fn every_format_is_a_legal_template_that_covers_the_word() -> TestResult {
    let formats = formats();

    assert!(!formats.is_empty(), "the ISA has no format");

    for format in formats {
        assert_template(format)?;
        assert_coverage(format)?;
        assert_codes(format)?;
    }

    Ok(())
}

#[test]
fn a_predicate_field_is_an_operand() {
    assert!(PREDICATED.fields[1].needs_value(), "pd carries an operand");
}
