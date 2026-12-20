use crate::instruction::format::fits;
use crate::test::{TestResult, spec};
use crate::{
    Category, ElementKind, FieldKind, FieldSpec, INSTRUCTIONS, InstructionSpec,
    Opcode, SlotSpec,
};

const GPR_WIDTH: u32 = 6;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SignatureSlot {
    Field(FieldKind),
    Element(ElementKind),
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct AssemblySignature {
    lhs: Vec<SignatureSlot>,
    modifiers: Vec<(FieldKind, bool)>,
    operands: Vec<SignatureSlot>,
    suffix: Option<SignatureSlot>,
}

fn slot_kind(spec: &InstructionSpec, slot: SlotSpec) -> Option<SignatureSlot> {
    match slot {
        SlotSpec::Field(name) => {
            spec.field(name).map(|f| SignatureSlot::Field(f.kind))
        }
        SlotSpec::Element(label) => spec
            .format
            .elements
            .iter()
            .find(|el| el.label == label)
            .map(|el| SignatureSlot::Element(el.kind)),
    }
}

fn assembly_signature(spec: &InstructionSpec) -> AssemblySignature {
    let syntax = spec.format.syntax;
    let lhs = syntax
        .lhs
        .iter()
        .filter_map(|slot| slot_kind(spec, *slot))
        .collect();
    let modifiers = syntax
        .modifiers
        .iter()
        .filter_map(|m| spec.field(m.field).map(|f| (f.kind, m.required)))
        .collect();
    let operands = syntax
        .operands
        .iter()
        .filter_map(|slot| slot_kind(spec, *slot))
        .collect();
    let suffix = syntax.suffix.and_then(|slot| slot_kind(spec, slot));

    AssemblySignature {
        lhs,
        modifiers,
        operands,
        suffix,
    }
}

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
        assert!(!spec.summary.is_empty(), "{} has empty summary", spec.id);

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
            fits(spec.opcode.code(), opcode.width()),
            "the opcode {:#x} of {} needs more than {} bits",
            spec.opcode.code(),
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
fn structured_opcodes_satisfy_group_and_parity_invariants() -> TestResult {
    for (expected, category) in Category::ALL.iter().copied().enumerate() {
        assert_eq!(usize::from(category.code()), expected);
    }

    for spec in INSTRUCTIONS.iter().copied() {
        assert!(
            !spec.opcode.is_vector(),
            "{} must be a scalar instruction",
            spec.id
        );
        assert_ne!(
            spec.opcode.code(),
            Opcode::RESERVED_ZERO,
            "{} uses reserved zero opcode",
            spec.id
        );
        assert_ne!(
            spec.opcode.code(),
            Opcode::RESERVED_MAX,
            "{} uses reserved max opcode",
            spec.id
        );
        assert_eq!(
            spec.opcode.group(),
            spec.category,
            "{} opcode group {:?} disagrees with category {:?}",
            spec.id,
            spec.opcode.group(),
            spec.category
        );
        assert!(
            u32::from(spec.opcode.minor()) < (1 << Opcode::MINOR_WIDTH),
            "{} minor {:#x} exceeds {} bits",
            spec.id,
            spec.opcode.minor(),
            Opcode::MINOR_WIDTH
        );
    }

    for (index, spec) in INSTRUCTIONS.iter().copied().enumerate() {
        for other in INSTRUCTIONS[index + 1..].iter().copied() {
            if spec.name != other.name {
                continue;
            }
            let (rr, ri) = if spec.field("rs2").is_some()
                && other.field("imm").is_some()
            {
                (spec, other)
            } else if other.field("rs2").is_some()
                && spec.field("imm").is_some()
            {
                (other, spec)
            } else {
                return Err(format!(
                    "same-named instructions {:?} must be an RR/RI pair",
                    spec.name
                )
                .into());
            };
            assert_eq!(
                rr.opcode.minor() & 1,
                0,
                "{} RR minor must have bit 0 clear",
                rr.id
            );
            assert_eq!(
                ri.opcode.minor(),
                rr.opcode.minor() | 1,
                "{} RI minor must equal RR minor | 1",
                ri.id
            );
        }
    }

    assert_eq!(Opcode::try_scalar(Category::Control, 0), None);
    assert_eq!(Opcode::try_scalar(Category::Control, 0x20), None);
    assert_eq!(
        Opcode::try_scalar(Category::Arithmetic, 1).map(Opcode::code),
        Some(0x021)
    );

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
        (0xff80_0000_0000_0000, 0x1000_0000_0000_0000)
    );
    assert_eq!(
        (immediate_add.mask(), immediate_add.pattern()),
        (0xff80_0000_0000_0000, 0x1080_0000_0000_0000)
    );
    assert_eq!(
        (load.mask(), load.pattern()),
        (0xff80_0000_0000_0000, 0x3000_0000_0000_0000)
    );
    assert_eq!(
        (store.mask(), store.pattern()),
        (0xff80_0000_0000_0000, 0x3080_0000_0000_0000)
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
        (0xff80_0000_0000_0000, 0x0100_0000_0000_0000)
    );
    assert_eq!(
        (exit.mask(), exit.pattern()),
        (0xff80_0000_0000_0000, 0x0080_0000_0000_0000)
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
        (0xff80_0000_0000_0000, 0x2000_0000_0000_0000)
    );
    assert_eq!(
        (immediate_cmp.mask(), immediate_cmp.pattern()),
        (0xff80_0000_0000_0000, 0x2080_0000_0000_0000)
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
fn assembly_signatures_cover_lhs_and_doc_metadata() -> TestResult {
    let load = spec("load")?;
    let store = spec("store")?;
    let br = spec("br")?;
    let exit = spec("exit")?;
    let load_sig = assembly_signature(load);
    let store_sig = assembly_signature(store);

    assert_eq!(load_sig.lhs, vec![SignatureSlot::Field(FieldKind::Gpr)]);
    assert!(matches!(
        store_sig.lhs.as_slice(),
        [SignatureSlot::Element(ElementKind::Address { .. })]
    ));
    assert_ne!(load_sig, store_sig);

    assert_eq!(load.category, Category::Memory);
    assert_eq!(br.category, Category::Control);
    assert_eq!(
        load.format.syntax.render_signature(load.name),
        "[@[!]{pred}] {rd} = load[.{cache}] {address} : {access_type}"
    );
    assert_eq!(
        store.format.syntax.render_signature(store.name),
        "[@[!]{pred}] {address} = store[.{cache}] {rs} : {type}"
    );
    assert_eq!(
        br.format.syntax.render_signature(br.name),
        "[@[!]{pred}] br {offset}"
    );
    assert_eq!(exit.format.syntax.render_signature(exit.name), "exit");

    for spec in crate::find("add") {
        assert_eq!(spec.category, Category::Arithmetic);
    }
    for spec in crate::find("cmp") {
        assert_eq!(spec.category, Category::Comparison);
    }

    Ok(())
}
