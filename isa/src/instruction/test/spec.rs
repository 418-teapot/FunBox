use crate::instruction::format::fits;
use crate::test::{TestResult, spec};
use crate::{ElementKind, FieldKind, FieldSpec, INSTRUCTIONS, InstructionSpec};

const GPR_WIDTH: u32 = 6;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SyntaxToken {
    Literal(&'static str),
    Blank,
    Name,
    Field(FieldKind),
    Element(ElementKind),
}

fn assembly_signature(spec: &InstructionSpec) -> Vec<SyntaxToken> {
    let mut tokens = Vec::new();
    let mut rest = spec.format.assembly;

    while let Some((before, after)) = rest.split_once('{') {
        if !before.is_empty() {
            if before.contains(char::is_whitespace) {
                tokens.push(SyntaxToken::Blank);
            } else {
                tokens.push(SyntaxToken::Literal(before));
            }
        }

        let Some((label, tail)) = after.split_once('}') else {
            break;
        };

        if label == "name" {
            tokens.push(SyntaxToken::Name);
        } else if let Some(element) = spec
            .format
            .elements
            .iter()
            .find(|element| element.label == label)
        {
            tokens.push(SyntaxToken::Element(element.kind));
        } else if let Some(field) = spec.field(label) {
            tokens.push(SyntaxToken::Field(field.kind));
        }

        rest = tail;
    }

    if !rest.is_empty() {
        tokens.push(SyntaxToken::Literal(rest));
    }

    // Start from `{name}` so an optional leading predicate cannot mask an
    // ambiguity when the predicate prefix is omitted.
    let name_pos = tokens
        .iter()
        .position(|token| *token == SyntaxToken::Name)
        .unwrap_or(0);

    tokens.split_off(name_pos)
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

    // Two instructions may share a mnemonic and operation; their binary
    // encodings must stay disjoint, and same-named instructions must differ in
    // assembly signature (e.g. register vs immediate operand kind) so assembly
    // remains unambiguous.
    for (index, spec) in INSTRUCTIONS.iter().copied().enumerate() {
        for other in INSTRUCTIONS[index + 1..].iter().copied() {
            if spec.name == other.name {
                assert_ne!(
                    assembly_signature(spec),
                    assembly_signature(other),
                    "instructions named {:?} share an ambiguous assembly \
                     signature",
                    spec.name
                );
            }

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
    let add_specs: Vec<_> = crate::find("add").collect();
    let [register_add, immediate_add] = add_specs.as_slice() else {
        return Err(format!(
            "expected 2 specs for \"add\", found {}",
            add_specs.len()
        )
        .into());
    };
    let load = spec("load")?;
    let store = spec("store")?;

    assert_layout(
        "add (rr)",
        register_add.format.fields,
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
        "add (ri)",
        immediate_add.format.fields,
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
        (register_add.mask(), register_add.pattern()),
        (0xff80_0000_0000_0000, 0x0080_0000_0000_0000)
    );
    assert_eq!(
        (immediate_add.mask(), immediate_add.pattern()),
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
        ["add", "add", "load", "store"],
        "the instructions of the ISA"
    );
}
