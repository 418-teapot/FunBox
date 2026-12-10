use crate::instruction::format::fits;
use crate::test::{TestResult, spec};
use crate::{FieldKind, FieldSpec, INSTRUCTIONS};

const GPR_WIDTH: u32 = 6;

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
    let load = spec("load")?;
    let store = spec("store")?;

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
    assert_layout(
        load.name,
        load.format.fields,
        &[
            ("opcode", 9, FieldKind::Opcode),
            ("space", 3, FieldKind::Space),
            ("width", 2, FieldKind::Width),
            ("cache", 3, FieldKind::Cache),
            ("pred", 3, FieldKind::Predicate),
            ("rd", GPR_WIDTH, FieldKind::Gpr),
            ("base", GPR_WIDTH, FieldKind::Gpr),
            ("reserved", 7, FieldKind::Reserved),
            ("ext", 1, FieldKind::Extension),
            ("offset", 24, FieldKind::Offset),
        ],
    );
    assert_layout(
        store.name,
        store.format.fields,
        &[
            ("opcode", 9, FieldKind::Opcode),
            ("space", 3, FieldKind::Space),
            ("width", 2, FieldKind::Width),
            ("cache", 3, FieldKind::Cache),
            ("pred", 3, FieldKind::Predicate),
            ("reserved0", 6, FieldKind::Reserved),
            ("base", GPR_WIDTH, FieldKind::Gpr),
            ("rs", GPR_WIDTH, FieldKind::Gpr),
            ("reserved1", 2, FieldKind::Reserved),
            ("offset", 24, FieldKind::Offset),
        ],
    );

    assert_eq!(
        (add.mask(), add.pattern()),
        (0xff80_0000_0000_0000, 0x0080_0000_0000_0000)
    );
    assert_eq!(
        (addi.mask(), addi.pattern()),
        (0xff80_0000_0000_0000, 0x0100_0000_0000_0000)
    );
    assert_eq!(
        (load.mask(), load.pattern()),
        (0xff80_0000_0000_0000, 0x0180_0000_0000_0000)
    );
    assert_eq!(
        (store.mask(), store.pattern()),
        (0xff80_0000_0000_0000, 0x0200_0000_0000_0000)
    );

    Ok(())
}

#[test]
fn the_isa_holds_the_documented_instructions() {
    let names: Vec<&str> = INSTRUCTIONS.iter().map(|spec| spec.name).collect();

    assert_eq!(
        names,
        ["add", "addi", "load", "store"],
        "the instructions of the ISA"
    );
}
