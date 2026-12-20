mod cmp;
mod control;
mod format;
mod load;
mod semantic;
mod spec;
mod store;

use super::format::width_mask;
use crate::instruction::spec::{ADD_RI, ADD_RR};
use crate::test::PREDICATED_OP;
use crate::test::TestResult;
use crate::test_utils::{
    LoadFields, StoreFields, add, add_imm, br, exit, load, store,
};
use crate::{
    AccessWidth, AddressSpace, CachePolicy, Category, Condition, Error,
    Extension, FieldKind, FieldSpec, FormatSpec, GPR_COUNT, INSTRUCTIONS,
    Instruction, InstructionSpec, Opcode, Operation, PREDICATE_COUNT,
    PREDICATE_TRUE, RoundingMode, SlotSpec, SyntaxSpec, Type, Value, decode,
};

fn set_field(word: u64, field: &FieldSpec, value: u64) -> u64 {
    (word & !field.mask()) | value << field.lsb
}

#[track_caller]
fn assert_same_operands(left: &Instruction, right: &Instruction) {
    for field in left.spec().format.fields {
        assert_eq!(
            right.value(field.name),
            left.value(field.name),
            "{} reads {} differently",
            left.spec().name,
            field.name
        );
    }
}

fn assert_round_trip(
    instruction: &Instruction,
) -> Result<(), Box<dyn std::error::Error>> {
    let decoded = decode(instruction.word())?;

    assert_eq!(
        decoded.spec().name,
        instruction.spec().name,
        "{instruction:?} decoded as {}",
        decoded.spec().name
    );
    assert_eq!(
        decoded.word(),
        instruction.word(),
        "{instruction:?} lost bits"
    );
    assert_same_operands(&decoded, instruction);

    Ok(())
}

/// The first unmapped code of a field whose kind defines a discrete vocabulary.
fn unmapped_code(field: &FieldSpec) -> Option<u64> {
    let mut codes = 0..=width_mask(field.width());

    match field.kind {
        FieldKind::Type => codes.find(|code| Type::from_code(*code).is_none()),
        FieldKind::Rounding => {
            codes.find(|code| RoundingMode::from_code(*code).is_none())
        }
        FieldKind::Condition => {
            codes.find(|code| Condition::from_code(*code).is_none())
        }
        FieldKind::Space => {
            codes.find(|code| AddressSpace::from_code(*code).is_none())
        }
        FieldKind::Width => {
            codes.find(|code| AccessWidth::from_code(*code).is_none())
        }
        FieldKind::Cache => {
            codes.find(|code| CachePolicy::from_code(*code).is_none())
        }
        FieldKind::Extension => {
            codes.find(|code| Extension::from_code(*code).is_none())
        }
        FieldKind::Opcode
        | FieldKind::Bool
        | FieldKind::Reserved
        | FieldKind::Gpr
        | FieldKind::Predicate
        | FieldKind::Immediate
        | FieldKind::Offset => None,
    }
}

#[test]
fn words_match_the_documented_layout() -> TestResult {
    let register_form = add(Type::U64, RoundingMode::None, false, 1, 2, 3)?;
    let immediate_form =
        add_imm(Type::U64, RoundingMode::None, false, 1, 2, 0xdead_beef)?;

    // opcode 0x020 at bit 55, rd at 38, rs1 at 32, rs2 at 26.
    assert_eq!(register_form.word(), 0x1000_0042_0c00_0000);
    // opcode 0x021 at bit 55, rd at 38, rs1 at 32, imm at 0.
    assert_eq!(immediate_form.word(), 0x1080_0042_dead_beef);

    for instruction in [register_form, immediate_form] {
        assert_round_trip(&instruction)?;
    }

    // The type field carries the code of the type: `f8e5m2` 13, the last
    // float 19, and `bool` 31, which only a five-bit field holds.
    let cases = [
        (Type::F8e5m2, 0x1034_8042_0c00_0000_u64),
        (Type::F4e2m1fn, 0x104c_8042_0c00_0000),
        (Type::Bool, 0x107c_8042_0c00_0000),
    ];

    for (kind, expected) in cases {
        let instruction = add(kind, RoundingMode::Rne, false, 1, 2, 3)?;

        assert_eq!(instruction.word(), expected, "the word of a {kind:?} add");
        assert_eq!(instruction.type_of("type"), Some(kind));
        assert_round_trip(&instruction)?;
    }

    // A word of only the fixed bits decodes when zero is valid for every field; `store` requires `wb`.
    for spec in INSTRUCTIONS.iter().copied() {
        if spec.operation == Operation::Store {
            assert_eq!(decode(spec.pattern()), Err(Error::InvalidEncoding));
            let minimal_store = spec.pattern() | (CachePolicy::Wb.code() << 47);
            let decoded = decode(minimal_store)?;
            assert_eq!(decoded.spec().name, spec.name);
            assert_eq!(decoded.word(), minimal_store);
        } else {
            let decoded = decode(spec.pattern())?;

            assert_eq!(decoded.spec().name, spec.name);
            assert_eq!(decoded.word(), spec.pattern());
        }
    }

    Ok(())
}

#[test]
fn every_type_rounding_and_saturation_round_trips() -> TestResult {
    let last = GPR_COUNT - 1;

    for kind in Type::ALL.iter().copied() {
        for rounding in RoundingMode::ALL.iter().copied() {
            for sat in [false, true] {
                let samples = [
                    add(kind, rounding, sat, last, 17, 42)?,
                    add_imm(kind, rounding, sat, last, 17, 0xdead_beef)?,
                ];

                for instruction in samples {
                    assert_round_trip(&instruction)?;
                }
            }
        }
    }

    Ok(())
}

#[test]
fn immediates_keep_their_raw_bits() -> TestResult {
    for imm in [0, 1, 0x7fff_ffff, 0x8000_0000, 0xffff_fffe, 0xffff_ffff] {
        let instruction =
            add_imm(Type::U64, RoundingMode::None, false, 5, 6, imm)?;

        assert_eq!(instruction.immediate_of("imm"), Some(imm));
        assert_round_trip(&instruction)?;
    }

    Ok(())
}

#[test]
fn every_general_purpose_register_round_trips() -> TestResult {
    for index in 0..GPR_COUNT {
        let instruction =
            add(Type::U64, RoundingMode::None, false, index, index, index)?;

        for name in ["rd", "rs1", "rs2"] {
            assert_eq!(
                instruction.gpr_of(name),
                Some(index),
                "{name} = r{index} read back wrong"
            );
        }

        assert_round_trip(&instruction)?;
    }

    Ok(())
}

#[test]
fn unmapped_field_values_do_not_decode() -> TestResult {
    let samples = [
        add(Type::U64, RoundingMode::None, false, 1, 2, 3)?,
        add_imm(Type::U64, RoundingMode::None, false, 1, 2, 3)?,
        load(LoadFields {
            space: AddressSpace::Global,
            width: AccessWidth::W32,
            cache: CachePolicy::Ca,
            pred: PREDICATE_TRUE,
            pred_inv: false,
            rd: 1,
            base: 2,
            ext: Extension::Sign,
            offset: 4,
        })?,
        store(StoreFields {
            space: AddressSpace::Global,
            width: AccessWidth::W32,
            cache: CachePolicy::Wb,
            pred: PREDICATE_TRUE,
            pred_inv: false,
            base: 2,
            rs: 1,
            offset: 4,
        })?,
        br(PREDICATE_TRUE, true, -3)?,
        exit()?,
    ];

    for instruction in samples {
        for field in instruction.spec().format.fields {
            let Some(code) = unmapped_code(field) else {
                continue;
            };
            let word = set_field(instruction.word(), field, code);

            assert_eq!(
                decode(word).err(),
                Some(Error::InvalidEncoding),
                "{} {} {code:#x} decoded",
                instruction.spec().name,
                field.name
            );
        }
    }

    Ok(())
}

#[test]
fn a_word_without_the_fixed_bits_does_not_decode() {
    assert_eq!(
        Instruction::new(&ADD_RR, 0).err(),
        Some(Error::InvalidEncoding),
        "the word without an opcode decoded"
    );
    assert_eq!(
        Instruction::new(&ADD_RR, ADD_RI.pattern()).err(),
        Some(Error::InvalidEncoding),
        "the opcode of immediate add decoded as register add"
    );
}

#[test]
fn reserved_bits_carry_no_identity() -> TestResult {
    let samples = [
        add(Type::U64, RoundingMode::None, false, 1, 2, 3)?,
        add(Type::F32, RoundingMode::Rne, true, 5, 6, 7)?,
        add_imm(Type::S8, RoundingMode::None, false, 1, 2, 3)?,
        add_imm(Type::U64, RoundingMode::Rtz, true, 5, 6, 0xdead_beef)?,
        load(LoadFields {
            space: AddressSpace::Param,
            width: AccessWidth::W64,
            cache: CachePolicy::Cv,
            pred: PREDICATE_TRUE,
            pred_inv: false,
            rd: 63,
            base: 62,
            ext: Extension::Sign,
            offset: -1,
        })?,
        store(StoreFields {
            space: AddressSpace::Local,
            width: AccessWidth::W64,
            cache: CachePolicy::Wt,
            pred: PREDICATE_TRUE,
            pred_inv: false,
            base: 62,
            rs: 63,
            offset: -1,
        })?,
        br(PREDICATE_TRUE, true, -1)?,
        exit()?,
    ];

    for instruction in samples {
        for field in instruction.spec().format.fields {
            if !matches!(field.kind, FieldKind::Reserved) {
                continue;
            }

            assert_eq!(
                instruction.word() & field.mask(),
                0,
                "{} {} did not encode as zero",
                instruction.spec().name,
                field.name
            );

            let ones =
                set_field(instruction.word(), field, width_mask(field.width()));
            let decoded = decode(ones)?;

            assert_eq!(
                decoded.spec().name,
                instruction.spec().name,
                "{} {} = all ones decoded as another instruction",
                instruction.spec().name,
                field.name
            );
            assert_same_operands(&decoded, &instruction);
        }
    }

    Ok(())
}

#[test]
fn the_builder_checks_the_fields_it_is_given() -> TestResult {
    assert_eq!(
        ADD_RR.builder().set("imm", Value::Immediate(1)).err(),
        Some(Error::UnknownField("imm".to_owned()))
    );
    assert_eq!(
        ADD_RR.builder().set("opcode", Value::Immediate(1)).err(),
        Some(Error::WrongKind("opcode".to_owned()))
    );
    assert_eq!(
        ADD_RR.builder().set("reserved1", Value::Immediate(1)).err(),
        Some(Error::WrongKind("reserved1".to_owned()))
    );
    assert_eq!(
        ADD_RR.builder().set("rd", Value::Flag(true)).err(),
        Some(Error::WrongKind("rd".to_owned()))
    );
    // Index 64 is outside the file of 64 registers, in every register field.
    for name in ["rd", "rs1", "rs2"] {
        assert_eq!(
            ADD_RR.builder().set(name, Value::Gpr(GPR_COUNT)).err(),
            Some(Error::RegisterOutOfRange(name.to_owned())),
            "{name} = r{GPR_COUNT} was accepted"
        );
    }

    let missing = ADD_RR
        .builder()
        .set("type", Value::Type(Type::U64))?
        .set("rounding", Value::Rounding(RoundingMode::None))?
        .set("sat", Value::Flag(false))?
        .set("rd", Value::Gpr(1))?
        .set("rs1", Value::Gpr(2))?
        .build();

    assert_eq!(
        missing.err(),
        Some(Error::UnsetField("rs2".to_owned())),
        "a word with an unset operand was built"
    );

    Ok(())
}

#[test]
fn the_builder_refuses_to_set_a_field_twice() -> TestResult {
    // Orring a second value onto the first would corrupt both, so the builder
    // refuses it.
    for (first, second) in [(1, 2), (2, 1), (1, 1)] {
        assert_eq!(
            ADD_RR
                .builder()
                .set("rd", Value::Gpr(first))?
                .set("rd", Value::Gpr(second))
                .err(),
            Some(Error::DuplicateField("rd".to_owned())),
            "rd = r{first} then rd = r{second} was accepted"
        );
    }

    assert_eq!(
        ADD_RR
            .builder()
            .set("type", Value::Type(Type::U64))?
            .set("type", Value::Type(Type::F32))
            .err(),
        Some(Error::DuplicateField("type".to_owned()))
    );

    Ok(())
}

/// A test format with a four-bit immediate, which exercises the width check of
/// the builder.
static NARROW: FormatSpec = FormatSpec {
    name: "Narrow",
    syntax: SyntaxSpec {
        guard: None,
        lhs: &[],
        modifiers: &[],
        operands: &[SlotSpec::Field("imm")],
        suffix: None,
    },
    fields: &[
        FieldSpec {
            name: "opcode",
            msb: 63,
            lsb: 56,
            kind: FieldKind::Opcode,
        },
        FieldSpec {
            name: "imm",
            msb: 3,
            lsb: 0,
            kind: FieldKind::Immediate,
        },
    ],
    elements: &[],
};

/// The instruction the width test builds in [`NARROW`].
static NARROW_OP: InstructionSpec = InstructionSpec {
    id: "Narrow",
    name: "narrow",
    summary: "Synthetic narrow immediate instruction for format testing.",
    category: Category::Arithmetic,
    operation: Operation::Add,
    format: &NARROW,
    opcode: Opcode::scalar(Category::Arithmetic, 0x1e),
};

#[test]
fn the_builder_refuses_values_too_wide_for_their_field() -> TestResult {
    assert_eq!(
        NARROW_OP.builder().set("imm", Value::Immediate(0x10)).err(),
        Some(Error::TooWide("imm".to_owned())),
        "a value of 5 bits was stored in a field of 4"
    );

    let instruction = NARROW_OP
        .builder()
        .set("imm", Value::Immediate(0x0f))?
        .build()?;

    assert_eq!(instruction.word(), 0x3e00_0000_0000_000f);
    assert_eq!(instruction.immediate_of("imm"), Some(0x0f));
    assert_eq!(
        decode(instruction.word()).err(),
        Some(Error::InvalidEncoding)
    );

    Ok(())
}

fn predicated(pd: Value, rs1: Value) -> Result<Instruction, crate::Error> {
    PREDICATED_OP
        .builder()
        .set("pd", pd)?
        .set("rs1", rs1)?
        .build()
}

#[test]
fn predicates_carry_the_documented_codes() -> TestResult {
    // The predicate and the whole word: opcode 0x5d at bit 56, the predicate
    // at bit 53, r63 at bit 47.
    let cases = [
        (0, 0x5d1f_8000_0000_0000_u64),
        (6, 0x5ddf_8000_0000_0000),
        (PREDICATE_TRUE, 0x5dff_8000_0000_0000),
    ];

    for (predicate, word) in cases {
        let built = predicated(Value::Predicate(predicate), Value::Gpr(63))?;

        assert_eq!(built.word(), word, "the word of p{predicate}");
        assert_eq!(built.predicate_of("pd"), Some(predicate));
        assert_eq!(built.gpr_of("pd"), None, "pd read as a register");

        let decoded = Instruction::new(&PREDICATED_OP, built.word())?;

        assert_eq!(decoded.predicate_of("pd"), Some(predicate));
    }

    Ok(())
}

#[test]
fn a_predicate_and_a_register_do_not_stand_in_for_each_other() {
    assert_eq!(
        predicated(Value::Gpr(1), Value::Gpr(2)).err(),
        Some(Error::WrongKind("pd".to_owned())),
        "a register was stored in the predicate field"
    );
    assert_eq!(
        predicated(Value::Predicate(1), Value::Predicate(2)).err(),
        Some(Error::WrongKind("rs1".to_owned())),
        "a predicate was stored in the register field"
    );
    assert_eq!(
        predicated(Value::Predicate(PREDICATE_COUNT), Value::Gpr(1)).err(),
        Some(Error::RegisterOutOfRange("pd".to_owned())),
        "the predicate past the ones of the ISA was accepted"
    );
}
