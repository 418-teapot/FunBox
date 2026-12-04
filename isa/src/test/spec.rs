//! Tests for the static tables of the ISA.

use super::{TestResult, spec};
use crate::format::{FieldKind, FieldSpec, FormatSpec, fits};
use crate::{
    GPR_COUNT, GPR_ZERO, INSTRUCTIONS, PREDICATE_COUNT, PREDICATE_TRUE,
    RoundingMode, Type,
};

const NAME: &str = "{name}";

const GPR_WIDTH: u32 = 6;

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
/// field, and each of them at most once.
fn assert_template(format: &FormatSpec) -> Result<(), String> {
    if !format.assembly.contains(NAME) {
        return Err(format!("{:?} does not assemble {NAME}", format.assembly));
    }

    let mut seen: Vec<&str> = Vec::new();

    for label in placeholders(format.assembly)? {
        if label != "name"
            && !format.fields.iter().any(|field| field.name == label)
        {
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

/// Asserts that the field of `format` can store every code of its kind.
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

/// The name, width and kind the ISA must state for one field.
type Expected = (&'static str, u32, FieldKind);

fn assert_layout(spec_name: &str, actual: &[FieldSpec], expected: &[Expected]) {
    let actual: Vec<(&str, u32, FieldKind)> = actual
        .iter()
        .map(|field| (field.name, field.width(), field.kind))
        .collect();

    assert_eq!(actual, expected, "the fields of {spec_name}");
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
fn every_instruction_binds_one_opcode_and_stands_alone() -> TestResult {
    assert!(!INSTRUCTIONS.is_empty(), "the ISA has no instruction");

    for spec in INSTRUCTIONS.iter().copied() {
        let opcodes: Vec<&FieldSpec> = spec
            .format
            .fields
            .iter()
            .filter(|field| matches!(field.kind, FieldKind::Opcode))
            .collect();

        assert_eq!(
            opcodes.len(),
            1,
            "{} binds {} opcode fields",
            spec.name,
            opcodes.len()
        );

        let [opcode] = opcodes.as_slice() else {
            return Err(
                format!("{} binds no single opcode field", spec.name).into()
            );
        };

        assert!(
            fits(spec.opcode, opcode.width()),
            "the opcode {:#x} of {} needs more than {} bits",
            spec.opcode,
            spec.name,
            opcode.width()
        );
    }

    // Two instructions may perform the same operation; their names and the
    // bits their words carry tell them apart.
    for (index, spec) in INSTRUCTIONS.iter().copied().enumerate() {
        for other in INSTRUCTIONS[index + 1..].iter().copied() {
            assert_ne!(spec.name, other.name, "duplicate instruction name");

            // A word matches a spec when it agrees on every bit of the spec's
            // mask, so two specs share an encoding when they pin the same
            // value at a bit both of them mask.
            assert_ne!(
                (spec.pattern() ^ other.pattern()) & spec.mask() & other.mask(),
                0,
                "{} and {} share an encoding",
                spec.name,
                other.name
            );
        }
    }

    Ok(())
}

#[test]
fn the_instructions_match_the_documented_layout() -> TestResult {
    let add = spec("add")?;
    let addi = spec("addi")?;

    assert_layout(
        add.name,
        add.format.fields,
        &[
            ("opcode", 9, FieldKind::Opcode),
            ("type", 5, FieldKind::Type),
            ("rounding", 3, FieldKind::Rounding),
            ("sat", 1, FieldKind::Bool),
            ("reserved0", 2, FieldKind::Reserved),
            ("rd", GPR_WIDTH, FieldKind::Gpr),
            ("rs1", GPR_WIDTH, FieldKind::Gpr),
            ("rs2", GPR_WIDTH, FieldKind::Gpr),
            ("reserved1", 26, FieldKind::Reserved),
        ],
    );
    assert_layout(
        addi.name,
        addi.format.fields,
        &[
            ("opcode", 9, FieldKind::Opcode),
            ("type", 5, FieldKind::Type),
            ("rounding", 3, FieldKind::Rounding),
            ("sat", 1, FieldKind::Bool),
            ("reserved0", 2, FieldKind::Reserved),
            ("rd", GPR_WIDTH, FieldKind::Gpr),
            ("rs1", GPR_WIDTH, FieldKind::Gpr),
            ("imm", u32::BITS, FieldKind::Immediate),
        ],
    );

    // The opcode slot is the only fixed field, so the mask covers it and the
    // pattern carries the opcode each instruction binds.
    assert_eq!(
        (add.mask(), add.pattern()),
        (0xff80_0000_0000_0000, 0x0080_0000_0000_0000)
    );
    assert_eq!(
        (addi.mask(), addi.pattern()),
        (0xff80_0000_0000_0000, 0x0100_0000_0000_0000)
    );

    Ok(())
}

#[test]
fn the_isa_holds_the_documented_instructions() {
    let names: Vec<&str> = INSTRUCTIONS.iter().map(|spec| spec.name).collect();

    assert_eq!(names, ["add", "addi"], "the instructions of the ISA");
}

#[test]
fn the_isa_states_the_documented_registers_and_predicates() {
    assert_eq!(GPR_COUNT, 64, "the general-purpose registers of the ISA");
    assert_eq!(GPR_ZERO, 0, "the general-purpose register that holds zero");
    assert_eq!(PREDICATE_COUNT, 8, "the predicates of the ISA");
    assert_eq!(PREDICATE_TRUE, 7, "the predicate that holds true");
}

#[test]
fn types_carry_the_documented_codes() {
    // Type, name, code, width, signedness and class.
    let rows = [
        (Type::U64, "u64", 0, 64, Some(false), "integer"),
        (Type::I64, "i64", 1, 64, Some(true), "integer"),
        (Type::U32, "u32", 2, 32, Some(false), "integer"),
        (Type::I32, "i32", 3, 32, Some(true), "integer"),
        (Type::U16, "u16", 4, 16, Some(false), "integer"),
        (Type::I16, "i16", 5, 16, Some(true), "integer"),
        (Type::U8, "u8", 6, 8, Some(false), "integer"),
        (Type::I8, "i8", 7, 8, Some(true), "integer"),
        (Type::F32, "f32", 8, 32, None, "float"),
        (Type::Tf32, "tf32", 9, 32, None, "float"),
        (Type::F16, "f16", 10, 16, None, "float"),
        (Type::Bf16, "bf16", 11, 16, None, "float"),
        (Type::F8e8m0fnu, "f8e8m0fnu", 12, 8, None, "float"),
        (Type::F8e5m2, "f8e5m2", 13, 8, None, "float"),
        (Type::F8e5m2fnuz, "f8e5m2fnuz", 14, 8, None, "float"),
        (Type::F8e4m3fn, "f8e4m3fn", 15, 8, None, "float"),
        (Type::F8e4m3fnuz, "f8e4m3fnuz", 16, 8, None, "float"),
        (Type::F6e3m2fn, "f6e3m2fn", 17, 6, None, "float"),
        (Type::F6e2m3fn, "f6e2m3fn", 18, 6, None, "float"),
        (Type::F4e2m1fn, "f4e2m1fn", 19, 4, None, "float"),
        (Type::Bool, "bool", 31, 1, None, "bool"),
    ];

    assert_eq!(Type::ALL.len(), rows.len(), "the ISA has other types");

    for (kind, name, code, width, signed, class) in rows {
        assert_eq!(kind.name(), name, "the name of {kind:?}");
        assert_eq!(kind.code(), code, "the code of {name}");
        assert_eq!(Type::from_code(code), Some(kind), "the type of {code}");
        assert_eq!(Type::from_name(name), Some(kind), "the type of {name}");
        assert_eq!(kind.width(), width, "the width of {name}");
        assert_eq!(kind.signedness(), signed, "the signedness of {name}");
        assert_eq!(
            kind.is_integer(),
            class == "integer",
            "the class of {name}"
        );
        assert_eq!(kind.is_float(), class == "float", "the class of {name}");
    }
}

#[test]
fn rounding_modes_carry_the_documented_codes() {
    let rows = [
        (RoundingMode::None, "none", 0),
        (RoundingMode::Rne, "rne", 1),
        (RoundingMode::Rtz, "rtz", 2),
        (RoundingMode::Rdn, "rdn", 3),
        (RoundingMode::Rup, "rup", 4),
        (RoundingMode::Rmm, "rmm", 5),
    ];

    assert_eq!(
        RoundingMode::ALL.len(),
        rows.len(),
        "the ISA has other rounding modes"
    );

    for (mode, name, code) in rows {
        assert_eq!(mode.name(), name, "the name of {mode:?}");
        assert_eq!(mode.code(), code, "the code of {name}");
        assert_eq!(
            RoundingMode::from_code(code),
            Some(mode),
            "the mode of {code}"
        );
        assert_eq!(
            RoundingMode::from_name(name),
            Some(mode),
            "the mode of {name}"
        );
    }
}
