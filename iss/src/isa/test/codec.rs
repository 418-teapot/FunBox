//! Tests for encoding and decoding between instructions and words.

use std::collections::BTreeSet;

use super::{TestResult, spec_of};
use crate::isa::spec::{Field, FieldKind, width_mask};
use crate::isa::{
    DecodeError, Instruction, InstructionWord, Isa, RoundingMode, Type,
};
use crate::regs::COUNT;

const TYPES: [Type; 21] = [
    Type::U64,
    Type::I64,
    Type::U32,
    Type::I32,
    Type::U16,
    Type::I16,
    Type::U8,
    Type::I8,
    Type::F32,
    Type::Tf32,
    Type::F16,
    Type::Bf16,
    Type::F8e8m0fnu,
    Type::F8e5m2,
    Type::F8e5m2fnuz,
    Type::F8e4m3fn,
    Type::F8e4m3fnuz,
    Type::F6e3m2fn,
    Type::F6e2m3fn,
    Type::F4e2m1fn,
    Type::Bool,
];

const ROUNDINGS: [RoundingMode; 6] = [
    RoundingMode::None,
    RoundingMode::Rne,
    RoundingMode::Rtz,
    RoundingMode::Rdn,
    RoundingMode::Rup,
    RoundingMode::Rmm,
];

fn add(
    kind: Type,
    rounding: RoundingMode,
    sat: bool,
    rd: usize,
    rs1: usize,
    rs2: usize,
) -> Instruction {
    Instruction::Add {
        kind,
        rounding,
        sat,
        rd,
        rs1,
        rs2,
    }
}

fn addi(
    kind: Type,
    rounding: RoundingMode,
    sat: bool,
    rd: usize,
    rs1: usize,
    imm: u32,
) -> Instruction {
    Instruction::Addi {
        kind,
        rounding,
        sat,
        rd,
        rs1,
        imm,
    }
}

/// Asserts that `instruction` survives the word and the byte form, and
/// that both byte paths agree with [`InstructionWord`].
fn assert_round_trip(isa: &Isa, instruction: &Instruction) -> TestResult {
    let word = isa
        .encode(instruction)
        .ok_or("the instruction did not encode")?;
    let bytes = word.to_le_bytes();

    assert_eq!(isa.decode(word), Ok(*instruction));
    assert_eq!(isa.encode_bytes(instruction), Some(bytes));
    assert_eq!(isa.decode_bytes(bytes), Ok(*instruction));

    Ok(())
}

/// Returns `word` with the bits of `field` replaced by `value`.
fn set_field(
    word: InstructionWord,
    field: &Field,
    value: u64,
) -> InstructionWord {
    let mask = width_mask(field.width) << field.lsb;
    let bits = (word.to_bits() & !mask) | (value << field.lsb);

    InstructionWord::from_bits(bits)
}

/// Returns a code of `field` that the loaded table leaves unmapped and
/// that the field can hold, when one exists. Every register index, flag
/// and immediate of the field width maps, and a fixed field carries its
/// own value, so only `Type` and `Rounding` fields can have one.
fn unmapped_code(isa: &Isa, field: &Field) -> Option<u64> {
    let codes: Vec<u64> = match field.kind {
        FieldKind::Type => isa.types.values().map(|info| info.code).collect(),
        FieldKind::Rounding => isa.roundings.values().copied().collect(),
        FieldKind::Fixed(_)
        | FieldKind::Reserved
        | FieldKind::Register
        | FieldKind::Bool
        | FieldKind::Immediate => return None,
    };
    let used: BTreeSet<u64> = codes.into_iter().collect();

    // The table uses at most `used.len()` codes, so one of the first
    // `used.len() + 1` codes of the width is free unless the table fills
    // the field.
    (0..=width_mask(field.width))
        .take(used.len() + 1)
        .find(|code| !used.contains(code))
}

#[test]
fn every_type_rounding_and_saturation_round_trips() -> TestResult {
    let isa = Isa::load()?;
    let last = COUNT - 1;

    for kind in TYPES {
        for rounding in ROUNDINGS {
            for sat in [false, true] {
                let samples = [
                    add(kind, rounding, sat, last, 17, 42),
                    addi(kind, rounding, sat, last, 17, 0xdead_beef),
                ];

                for instruction in samples {
                    assert_round_trip(&isa, &instruction)?;
                }
            }
        }
    }

    Ok(())
}

#[test]
fn words_match_the_documented_layout() -> TestResult {
    let isa = Isa::load()?;
    let add = add(Type::U64, RoundingMode::None, false, 1, 2, 3);
    let addi = addi(Type::U64, RoundingMode::None, false, 1, 2, 0xdead_beef);

    // opcode 0x01 at bit 55, rd at 38, rs1 at 32, rs2 at 26.
    assert_eq!(
        isa.encode(&add).map(InstructionWord::to_bits),
        Some(0x0080_0042_0c00_0000)
    );
    // opcode 0x02 at bit 55, rd at 38, rs1 at 32, imm at 0.
    assert_eq!(
        isa.encode(&addi).map(InstructionWord::to_bits),
        Some(0x0100_0042_dead_beef)
    );

    Ok(())
}

#[test]
fn type_codes_are_the_codes_of_the_table() -> TestResult {
    let isa = Isa::load()?;

    // The type field of `words_match_the_documented_layout` carries the
    // code the table states for the type: `f8e5m2` moved to 13, the last
    // float to 19, and `bool` to 31, which only a five-bit field holds.
    let cases = [
        (Type::F8e5m2, 0x00b4_8042_0c00_0000_u64),
        (Type::F4e2m1fn, 0x00cc_8042_0c00_0000),
        (Type::Bool, 0x00fc_8042_0c00_0000),
    ];

    for (kind, expected) in cases {
        let instruction = add(kind, RoundingMode::Rne, false, 1, 2, 3);

        assert_eq!(
            isa.encode(&instruction).map(InstructionWord::to_bits),
            Some(expected),
            "the word of a {kind:?} add"
        );
        assert_round_trip(&isa, &instruction)?;
    }

    Ok(())
}

#[test]
fn immediates_keep_their_raw_bits() -> TestResult {
    let isa = Isa::load()?;

    for imm in [0, 1, 0x7fff_ffff, 0x8000_0000, 0xffff_fffe, 0xffff_ffff] {
        let instruction = addi(Type::U64, RoundingMode::None, false, 5, 6, imm);

        assert_round_trip(&isa, &instruction)?;
    }

    Ok(())
}

#[test]
fn registers_outside_the_field_do_not_encode() -> TestResult {
    let isa = Isa::load()?;
    let last = COUNT - 1;

    for index in [0, last] {
        let samples = [
            add(Type::U64, RoundingMode::None, false, index, index, index),
            addi(Type::U64, RoundingMode::None, false, index, index, 1),
        ];

        for instruction in samples {
            assert_round_trip(&isa, &instruction)?;
        }
    }

    for (rd, rs1, rs2) in [(COUNT, 2, 3), (1, COUNT, 3), (1, 2, COUNT)] {
        let instruction =
            add(Type::U64, RoundingMode::None, false, rd, rs1, rs2);

        assert_eq!(
            isa.encode(&instruction),
            None,
            "r{rd} r{rs1} r{rs2} encoded"
        );
    }

    for (rd, rs1) in [(COUNT, 2), (1, COUNT)] {
        let instruction =
            addi(Type::U64, RoundingMode::None, false, rd, rs1, 1);

        assert_eq!(isa.encode(&instruction), None, "r{rd} r{rs1} encoded");
    }

    Ok(())
}

#[test]
fn unmapped_field_values_do_not_decode() -> TestResult {
    let isa = Isa::load()?;
    let samples = [
        add(Type::U64, RoundingMode::None, false, 1, 2, 3),
        addi(Type::U64, RoundingMode::None, false, 1, 2, 3),
    ];

    for instruction in samples {
        let name = instruction.name();
        let spec = spec_of(&isa, name).ok_or("the table lacks a sample")?;
        let word = isa.encode(&instruction).ok_or("a sample did not encode")?;

        for field in &spec.fields {
            let Some(value) = unmapped_code(&isa, field) else {
                continue;
            };
            let word = set_field(word, field, value);

            assert_eq!(
                isa.decode(word),
                Err(DecodeError::InvalidEncoding),
                "{name} {} {value:#x} decoded",
                field.name
            );
        }
    }

    Ok(())
}

#[test]
fn reserved_bits_carry_no_identity() -> TestResult {
    let isa = Isa::load()?;
    let samples = [
        add(Type::U64, RoundingMode::None, false, 1, 2, 3),
        add(Type::F32, RoundingMode::Rne, true, 5, 6, 7),
        addi(Type::I8, RoundingMode::None, false, 1, 2, 3),
        addi(Type::U64, RoundingMode::Rtz, true, 5, 6, 0xdead_beef),
    ];

    for instruction in samples {
        let name = instruction.name();
        let spec = spec_of(&isa, name).ok_or("the table lacks a sample")?;
        let word = isa.encode(&instruction).ok_or("a sample did not encode")?;

        for field in &spec.fields {
            if !matches!(field.kind, FieldKind::Reserved) {
                continue;
            }
            let mask = width_mask(field.width) << field.lsb;

            assert_eq!(
                word.to_bits() & mask,
                0,
                "{name} {} did not encode as zero",
                field.name
            );

            let ones = set_field(word, field, width_mask(field.width));

            assert_eq!(
                isa.decode(ones),
                Ok(instruction),
                "{name} {} = all ones decoded differently",
                field.name
            );
        }
    }

    Ok(())
}

#[test]
fn other_fixed_fields_still_carry_identity() -> TestResult {
    let isa = Isa::load()?;
    let samples = [
        add(Type::U64, RoundingMode::None, false, 1, 2, 3),
        addi(Type::U64, RoundingMode::None, false, 1, 2, 3),
    ];

    for instruction in samples {
        let name = instruction.name();
        let spec = spec_of(&isa, name).ok_or("the table lacks a sample")?;
        let word = isa.encode(&instruction).ok_or("a sample did not encode")?;

        for field in &spec.fields {
            let FieldKind::Fixed(value) = field.kind else {
                continue;
            };
            let flipped =
                set_field(word, field, value ^ width_mask(field.width));

            assert_ne!(
                isa.decode(flipped),
                Ok(instruction),
                "{name} {} carried no identity",
                field.name
            );
        }
    }

    Ok(())
}
