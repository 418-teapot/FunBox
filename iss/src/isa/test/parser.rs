//! Tests for loading the ISA table into the runtime model.

use std::collections::BTreeMap;
use std::fs;

use iss_schema::{
    FieldRole, Format, Label, Operation, Slot, Table, TypeClass, TypeInfo,
};

use super::{TestResult, spec_of};
use crate::isa::spec::{FieldKind, InstructionSpec, fits};
use crate::isa::word::InstructionWord;
use crate::isa::{Isa, IsaError, Type};
use crate::regs::Regs;

/// Placeholder every assembly template uses for the instruction name.
const NAME_PLACEHOLDER: &str = "{name}";

/// Returns the error of the table with the first `from` replaced by `to`.
fn error_of(
    from: &str,
    to: &str,
) -> Result<IsaError, Box<dyn std::error::Error>> {
    let source = fs::read_to_string(Isa::path())?;
    let edited = source.replacen(from, to, 1);

    assert_ne!(edited, source, "the table lacks {from:?}");

    Isa::parse(&edited)
        .err()
        .ok_or_else(|| format!("the table with {to:?} loaded").into())
}

/// Returns the labels of the `{...}` placeholders of `assembly`.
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

/// Verifies that `layout` assembles the name and only fields it declares.
fn check_format(name: &str, layout: &Format) -> Result<(), String> {
    let Format { assembly, fields } = layout;

    if !assembly.contains(NAME_PLACEHOLDER) {
        return Err(format!("format {name} does not assemble {{name}}"));
    }

    for label in placeholders(assembly)? {
        if label != "name" && !fields.contains_key(label) {
            return Err(format!(
                "format {name} assembles the unknown placeholder \
                 {{{label}}}"
            ));
        }
    }

    Ok(())
}

/// Verifies that `width` can store every `code` of its table.
fn check_codes(
    name: &str,
    width: u32,
    codes: impl Iterator<Item = u64>,
) -> Result<(), String> {
    for code in codes {
        if !fits(code, width) {
            return Err(format!(
                "field {name} is {width} bits wide and cannot store \
                 the code {code}"
            ));
        }
    }

    Ok(())
}

/// Verifies the width `slot` states, the codes it can store, and its role.
fn check_slot(
    name: &str,
    slot: &Slot,
    types: &BTreeMap<String, TypeInfo>,
    roundings: &BTreeMap<String, u64>,
) -> Result<(), String> {
    let [msb, lsb] = slot.bits;

    if msb < lsb {
        return Err(format!("field {name} has reversed bits {lsb}..={msb}"));
    }

    let width = msb - lsb + 1;
    let fixed = match slot.kind {
        Label::Register => Some(Regs::INDEX_BITS),
        Label::Bool => Some(1),
        Label::Immediate => Some(u32::BITS),
        Label::Type => {
            check_codes(name, width, types.values().map(|info| info.code))?;
            None
        }
        Label::Rounding => {
            check_codes(name, width, roundings.values().copied())?;
            None
        }
        Label::Opcode | Label::Reserved => None,
    };

    if let Some(fixed) = fixed {
        if width != fixed {
            return Err(format!(
                "field {name} is {width} bits wide, not {fixed}"
            ));
        }
    }

    // Only the fields that carry an operand state the direction of it;
    // which directions an instruction needs stays a layout matter.
    let operand = matches!(slot.kind, Label::Register | Label::Immediate);

    match (operand, slot.role) {
        (true, None) => {
            Err(format!("field {name} carries an operand but no role"))
        }
        (false, Some(_)) => Err(format!(
            "field {name} carries the role {:?} but no operand",
            slot.kind
        )),
        (true, Some(_)) | (false, None) => Ok(()),
    }
}

fn check_opcode(spec: &InstructionSpec) -> Result<(), String> {
    let opcodes = spec
        .fields
        .iter()
        .filter(|field| matches!(field.kind, FieldKind::Fixed(_)))
        .count();

    if opcodes == 1 {
        Ok(())
    } else {
        Err(format!("{} binds {opcodes} opcode fields", spec.name))
    }
}

/// The name, width, kind and role the table must state for one field.
type Expected = (&'static str, u32, FieldKind, Option<FieldRole>);

fn assert_layout(spec: &InstructionSpec, expected: &[Expected]) {
    let actual: Vec<(&str, u32, FieldKind, Option<FieldRole>)> = spec
        .fields
        .iter()
        .map(|field| (field.name.as_str(), field.width, field.kind, field.role))
        .collect();

    assert_eq!(actual, expected, "the fields of {}", spec.name);
}

#[test]
fn every_format_states_its_assembly_and_field_kinds() -> TestResult {
    let source = fs::read_to_string(Isa::path())?;
    let Table {
        types,
        rounding,
        format,
        ..
    } = toml::from_str::<Table>(&source)?;

    assert!(!format.is_empty(), "the table has no format");

    for (name, layout) in &format {
        check_format(name, layout)?;

        for (field, slot) in &layout.fields {
            check_slot(&format!("{name}.{field}"), slot, &types, &rounding)?;
        }
    }

    Ok(())
}

#[test]
fn every_instruction_covers_the_word_without_overlap() -> TestResult {
    let isa = Isa::load()?;

    assert!(!isa.instructions.is_empty(), "the table has no instruction");

    for spec in &isa.instructions {
        check_opcode(spec)?;

        let mut owners = vec![0_usize; InstructionWord::BITS as usize];

        for field in &spec.fields {
            let end = field.lsb + field.width;

            assert!(field.width > 0, "{} {} is empty", spec.name, field.name);
            assert!(
                end <= InstructionWord::BITS,
                "{} {} ends at bit {end}",
                spec.name,
                field.name
            );

            for bit in field.lsb..end {
                owners[bit as usize] += 1;
            }
        }

        let uncovered = owners.iter().filter(|count| **count == 0).count();
        let shared = owners.iter().filter(|count| **count > 1).count();

        assert_eq!(
            (uncovered, shared),
            (0, 0),
            "{} leaves {uncovered} bits uncovered and shares {shared}",
            spec.name
        );
    }

    Ok(())
}

#[test]
fn instructions_are_named_and_encoded_uniquely() -> TestResult {
    let isa = Isa::load()?;

    for (index, spec) in isa.instructions.iter().enumerate() {
        for other in &isa.instructions[index + 1..] {
            assert_ne!(spec.name, other.name, "duplicate instruction name");

            // A word matches a spec when it agrees on every bit of the
            // spec's mask, so two specs share an encoding when they pin
            // the same value at a bit both of them mask.
            assert_ne!(
                (spec.pattern ^ other.pattern) & spec.mask & other.mask,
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
fn add_and_addi_match_the_documented_encoding_and_codec() -> TestResult {
    let isa = Isa::load()?;
    let add = spec_of(&isa, "add").ok_or("the table lacks add")?;
    let addi = spec_of(&isa, "addi").ok_or("the table lacks addi")?;
    let input = Some(FieldRole::Input);
    let output = Some(FieldRole::Output);

    assert_layout(
        add,
        &[
            ("opcode", 9, FieldKind::Fixed(0x01), None),
            ("type", 5, FieldKind::Type, None),
            ("rounding", 3, FieldKind::Rounding, None),
            ("sat", 1, FieldKind::Bool, None),
            ("reserved0", 2, FieldKind::Reserved, None),
            ("rd", Regs::INDEX_BITS, FieldKind::Register, output),
            ("rs1", Regs::INDEX_BITS, FieldKind::Register, input),
            ("rs2", Regs::INDEX_BITS, FieldKind::Register, input),
            ("reserved1", 26, FieldKind::Reserved, None),
        ],
    );
    assert_layout(
        addi,
        &[
            ("opcode", 9, FieldKind::Fixed(0x02), None),
            ("type", 5, FieldKind::Type, None),
            ("rounding", 3, FieldKind::Rounding, None),
            ("sat", 1, FieldKind::Bool, None),
            ("reserved0", 2, FieldKind::Reserved, None),
            ("rd", Regs::INDEX_BITS, FieldKind::Register, output),
            ("rs1", Regs::INDEX_BITS, FieldKind::Register, input),
            ("imm", u32::BITS, FieldKind::Immediate, input),
        ],
    );

    // The opcode slot is the only fixed field, so the mask covers it and
    // the pattern carries the opcode each instruction binds.
    assert_eq!(
        (add.mask, add.pattern),
        (0xff80_0000_0000_0000, 0x0080_0000_0000_0000)
    );
    assert_eq!(
        (addi.mask, addi.pattern),
        (0xff80_0000_0000_0000, 0x0100_0000_0000_0000)
    );

    Ok(())
}

#[test]
fn loaded_types_carry_the_documented_metadata() -> TestResult {
    let isa = Isa::load()?;
    let rows: [(&str, u64, TypeClass, u32, Option<bool>); 21] = [
        ("u64", 0, TypeClass::Integer, 64, Some(false)),
        ("i64", 1, TypeClass::Integer, 64, Some(true)),
        ("u32", 2, TypeClass::Integer, 32, Some(false)),
        ("i32", 3, TypeClass::Integer, 32, Some(true)),
        ("u16", 4, TypeClass::Integer, 16, Some(false)),
        ("i16", 5, TypeClass::Integer, 16, Some(true)),
        ("u8", 6, TypeClass::Integer, 8, Some(false)),
        ("i8", 7, TypeClass::Integer, 8, Some(true)),
        ("f32", 8, TypeClass::Float, 32, None),
        ("tf32", 9, TypeClass::Float, 32, None),
        ("f16", 10, TypeClass::Float, 16, None),
        ("bf16", 11, TypeClass::Float, 16, None),
        ("f8e8m0fnu", 12, TypeClass::Float, 8, None),
        ("f8e5m2", 13, TypeClass::Float, 8, None),
        ("f8e5m2fnuz", 14, TypeClass::Float, 8, None),
        ("f8e4m3fn", 15, TypeClass::Float, 8, None),
        ("f8e4m3fnuz", 16, TypeClass::Float, 8, None),
        ("f6e3m2fn", 17, TypeClass::Float, 6, None),
        ("f6e2m3fn", 18, TypeClass::Float, 6, None),
        ("f4e2m1fn", 19, TypeClass::Float, 4, None),
        ("bool", 31, TypeClass::Bool, 1, None),
    ];

    assert_eq!(isa.types.len(), rows.len());

    for (name, code, class, width, signed) in rows {
        let kind = Type::from_name(name)
            .ok_or_else(|| format!("{name} is not a type"))?;
        let info = isa
            .types
            .get(name)
            .ok_or_else(|| format!("the table lacks {name}"))?;

        assert_eq!(
            (info.code, info.class, info.width, info.signed),
            (code, class, width, signed),
            "type {name}"
        );
        assert_eq!(kind.is_float(), class == TypeClass::Float, "{name}");
        assert_eq!(kind.is_integer(), class == TypeClass::Integer, "{name}");
        assert_eq!(kind.width(), width, "the width of {name}");
        assert_eq!(kind.signedness(), signed, "the signedness of {name}");
    }

    Ok(())
}

#[test]
fn loaded_instructions_state_their_operation_and_behavior() -> TestResult {
    let isa = Isa::load()?;

    for spec in &isa.instructions {
        let name = match spec.operation {
            Operation::Add => "add",
            Operation::Addi => "addi",
        };

        assert_eq!(spec.name, name, "the operation of {}", spec.name);
        assert!(
            !spec.behavior.summary.trim().is_empty(),
            "{} has no summary",
            spec.name
        );
        assert!(
            !spec.behavior.pseudocode.trim().is_empty(),
            "{} has no pseudocode",
            spec.name
        );
    }

    Ok(())
}

#[test]
fn structural_errors_are_parse_errors() -> TestResult {
    let cases = [
        ("unknown type key", "width = 64", "width = 64, align = 8"),
        ("missing type code", "code = 0, ", ""),
        ("unknown field kind", "kind = \"bool\"", "kind = \"flag\""),
        (
            "unknown format key",
            "[format.rr]",
            "[format.rr]\nextra = 1",
        ),
        (
            "unknown slot key",
            "kind = \"bool\"",
            "kind = \"bool\", align = 8",
        ),
        (
            "unknown entry key",
            "operation = \"add\"",
            "operation = \"add\"\ncycles = 1",
        ),
        (
            "unknown behavior key",
            "summary = \"Add two typed register operands.\"",
            "summary = \"Add two typed register operands.\"\nflags = 0",
        ),
        (
            "unknown operation",
            "operation = \"add\"",
            "operation = \"sub\"",
        ),
    ];

    for (case, from, to) in cases {
        assert!(
            matches!(error_of(from, to)?, IsaError::Parse(_)),
            "{case}: unexpected error"
        );
    }

    Ok(())
}

#[test]
fn invalid_bits_and_opcodes_are_rejected() -> TestResult {
    let cases = [
        ("reversed bits", "bits = [63, 55]", "bits = [55, 63]"),
        ("bits past the word", "bits = [63, 55]", "bits = [64, 55]"),
        (
            "opcode wider than its field",
            "opcode = 0x01",
            "opcode = 0x200",
        ),
        ("unknown format", "format = \"rr\"", "format = \"rx\""),
    ];

    for (case, from, to) in cases {
        assert!(
            matches!(error_of(from, to)?, IsaError::Invalid(_)),
            "{case}: unexpected error"
        );
    }

    Ok(())
}
