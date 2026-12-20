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

fn push_literal_tokens(tokens: &mut Vec<SyntaxToken>, text: &'static str) {
    let mut start = 0;
    let mut blank = None;

    for (index, character) in text.char_indices() {
        let is_blank = character.is_whitespace();

        if blank.is_some_and(|previous| previous != is_blank) {
            if blank == Some(true) {
                tokens.push(SyntaxToken::Blank);
            } else {
                tokens.push(SyntaxToken::Literal(&text[start..index]));
            }
            start = index;
        }

        blank = Some(is_blank);
    }

    if let Some(is_blank) = blank {
        if is_blank {
            tokens.push(SyntaxToken::Blank);
        } else {
            tokens.push(SyntaxToken::Literal(&text[start..]));
        }
    }
}

fn assembly_signature(spec: &InstructionSpec) -> Vec<SyntaxToken> {
    let mut tokens = Vec::new();
    let mut rest = spec.format.assembly;

    while let Some((before, after)) = rest.split_once('{') {
        push_literal_tokens(&mut tokens, before);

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

    push_literal_tokens(&mut tokens, rest);

    // Strip only the optional leading `@{pred} ` prefix so an omitted
    // predicate cannot mask an ambiguity, while keeping the LHS and `=`.
    if matches!(
        tokens.as_slice(),
        [
            SyntaxToken::Literal("@"),
            SyntaxToken::Field(FieldKind::Predicate),
            SyntaxToken::Blank,
            ..
        ]
    ) {
        tokens.drain(..3);
    }

    tokens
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
            ("reserved", 6, FieldKind::Reserved),
            ("pred_inv", 1, FieldKind::Bool),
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
            ("pred_inv", 1, FieldKind::Bool),
            ("reserved1", 1, FieldKind::Reserved),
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
fn control_instructions_match_the_documented_layout() -> TestResult {
    let br = spec("br")?;
    let exit = spec("exit")?;
    assert_layout(
        br.name,
        br.format.fields,
        &[
            ("opcode", 9, FieldKind::Opcode),
            ("reserved0", 8, FieldKind::Reserved),
            ("pred", 3, FieldKind::Predicate),
            ("reserved1", 18, FieldKind::Reserved),
            ("pred_inv", 1, FieldKind::Bool),
            ("reserved2", 1, FieldKind::Reserved),
            ("offset", 24, FieldKind::Offset),
        ],
    );
    assert_layout(
        exit.name,
        exit.format.fields,
        &[
            ("opcode", 9, FieldKind::Opcode),
            ("reserved", 55, FieldKind::Reserved),
        ],
    );
    assert_eq!(
        (br.mask(), br.pattern()),
        (0xff80_0000_0000_0000, 0x0380_0000_0000_0000)
    );
    assert_eq!(
        (exit.mask(), exit.pattern()),
        (0xff80_0000_0000_0000, 0x0400_0000_0000_0000)
    );

    Ok(())
}

#[test]
fn cmp_instructions_match_the_documented_layout() -> TestResult {
    let cmp_specs: Vec<_> = crate::find("cmp").collect();
    let [register_cmp, immediate_cmp] = cmp_specs.as_slice() else {
        return Err(format!(
            "expected 2 specs for \"cmp\", found {}",
            cmp_specs.len()
        )
        .into());
    };

    assert_layout(
        "cmp (rr)",
        register_cmp.format.fields,
        &[
            ("opcode", 9, FieldKind::Opcode),
            ("type", 5, FieldKind::Type),
            ("cond", 4, FieldKind::Condition),
            ("reserved0", 5, FieldKind::Reserved),
            ("pd", 3, FieldKind::Predicate),
            ("rs1", GPR_WIDTH, FieldKind::Gpr),
            ("rs2", GPR_WIDTH, FieldKind::Gpr),
            ("reserved1", 26, FieldKind::Reserved),
        ],
    );
    assert_layout(
        "cmp (ri)",
        immediate_cmp.format.fields,
        &[
            ("opcode", 9, FieldKind::Opcode),
            ("type", 5, FieldKind::Type),
            ("cond", 4, FieldKind::Condition),
            ("reserved0", 5, FieldKind::Reserved),
            ("pd", 3, FieldKind::Predicate),
            ("rs1", GPR_WIDTH, FieldKind::Gpr),
            ("imm", u32::BITS, FieldKind::Immediate),
        ],
    );
    assert_eq!(
        (register_cmp.mask(), register_cmp.pattern()),
        (0xff80_0000_0000_0000, 0x0280_0000_0000_0000)
    );
    assert_eq!(
        (immediate_cmp.mask(), immediate_cmp.pattern()),
        (0xff80_0000_0000_0000, 0x0300_0000_0000_0000)
    );

    Ok(())
}

#[test]
fn the_isa_holds_the_documented_instructions() {
    let names: Vec<&str> = INSTRUCTIONS.iter().map(|spec| spec.name).collect();

    assert_eq!(
        names,
        ["add", "add", "load", "store", "cmp", "cmp", "br", "exit"],
        "the instructions of the ISA"
    );
}

#[test]
fn assembly_signatures_cover_lhs_and_punctuation() -> TestResult {
    let load = spec("load")?;
    let store = spec("store")?;
    let load_sig = assembly_signature(load);
    let store_sig = assembly_signature(store);

    assert!(load_sig.contains(&SyntaxToken::Literal("=")));
    assert!(load_sig.contains(&SyntaxToken::Literal(":")));
    assert_eq!(load_sig[0], SyntaxToken::Field(FieldKind::Gpr));
    assert!(matches!(
        store_sig[0],
        SyntaxToken::Element(ElementKind::Address { .. })
    ));
    assert_ne!(load_sig, store_sig);

    Ok(())
}
