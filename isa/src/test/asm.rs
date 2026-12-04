//! Tests for the assembly text tools.

use super::TestResult;
use crate::asm::{self, SourceErrorKind as Kind};
use crate::format::FieldKind;
use crate::test::{assert_error, sample};
use crate::{Instruction, RoundingMode, Type};

/// Returns the word of `instruction` with every reserved bit set.
fn all_reserved_bits(instruction: &Instruction) -> u64 {
    let mut word = instruction.word();

    for field in instruction.spec().format.fields {
        if matches!(field.kind, FieldKind::Reserved) {
            word |= field.mask();
        }
    }

    word
}

#[test]
fn the_tools_round_trip_the_documented_words() -> TestResult {
    // The canonical text, then the word of the documented layout.
    let cases = [
        ("add.gpr.u64 r1, r2, r3", 0x0080_0042_0c00_0000_u64),
        ("addi.gpr.u64 r1, r2, 0xdeadbeef", 0x0100_0042_dead_beef),
        ("addi.gpr.u64 r1, r2, 0xffffffff", 0x0100_0042_ffff_ffff),
        ("add.gpr.f32.rne.sat r5, r6, r7", 0x00a0_c146_1c00_0000),
        (
            "addi.gpr.i32.rtz r63, r62, 0xffffffff",
            0x010d_0ffe_ffff_ffff,
        ),
        (
            "addi.gpr.u8.rup.sat r0, r1, 0x80000000",
            0x011a_4001_8000_0000,
        ),
    ];

    for (text, word) in cases {
        let instructions = asm::assemble(text)?;

        assert_eq!(
            instructions.len(),
            1,
            "{text:?} assembled to {} instructions",
            instructions.len()
        );
        assert_eq!(instructions[0].word(), word, "the word of {text:?}");
        assert_eq!(asm::text(&instructions[0]), text, "the text of {text:?}");
        assert_eq!(
            asm::disassemble(&instructions),
            format!("{text}\n"),
            "the text of the list holding {text:?}"
        );
    }

    Ok(())
}

#[test]
fn comments_blank_lines_and_blanks_stay_out_of_the_way() -> TestResult {
    let source = "\
# A whole line of comment, at the start of the file.
\tadd.gpr.u64   r1 ,\tr2,   r3   # and a comment after the operands

  addi.gpr.u8.rup.sat r0,r1,0x7f
# A last comment, with the file ending after it.
";

    let instructions = asm::assemble(source)?;

    assert_eq!(
        asm::disassemble(&instructions),
        "add.gpr.u64 r1, r2, r3\naddi.gpr.u8.rup.sat r0, r1, 0x0000007f\n"
    );

    Ok(())
}

#[test]
fn reserved_bits_come_back_zero() -> TestResult {
    for name in ["add", "addi"] {
        let instruction = sample(name, Type::F32, RoundingMode::Rne, true)?;
        let decoded = crate::decode(all_reserved_bits(&instruction))?;

        assert_ne!(
            decoded.word(),
            instruction.word(),
            "{name} carries no reserved bits"
        );

        let text = asm::text(&decoded);
        let assembled = asm::assemble(&text)?;

        assert_eq!(
            assembled[0].word(),
            instruction.word(),
            "the text {text:?} of {name} with its reserved bits set"
        );
    }

    Ok(())
}

#[test]
fn the_mnemonic_errors_state_the_line_and_the_column() -> TestResult {
    // Source, line, column, and what is wrong with it.
    let cases = [
        (
            "xr.gpr.u64 r1, r2, r3",
            1,
            1,
            Kind::UnknownInstruction("xr".to_owned()),
        ),
        (
            "add.gpr.u128 r1, r2, r3",
            1,
            9,
            Kind::UnknownType("u128".to_owned()),
        ),
        (
            "add.gpr.u64.none r1, r2, r3",
            1,
            12,
            Kind::UnknownModifier(".none".to_owned()),
        ),
        (
            "add.gpr.u64.false r1, r2, r3",
            1,
            12,
            Kind::UnknownModifier(".false".to_owned()),
        ),
        (
            "add.gpr.u64.sat.rne r1, r2, r3",
            1,
            16,
            Kind::UnknownModifier(".rne".to_owned()),
        ),
        (
            "add r1, r2, r3",
            1,
            4,
            Kind::Expected("\".gpr.\"".to_owned()),
        ),
        (
            "add.gpr. r1, r2, r3",
            1,
            9,
            Kind::Expected("a type name".to_owned()),
        ),
    ];

    for (source, line, column, kind) in cases {
        assert_error(source, line, column, &kind)?;
    }

    Ok(())
}
