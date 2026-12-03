//! Tests for the assembly text tools.

use super::TestResult;
use crate::asm::{self, SourceErrorKind as Kind};
use crate::format::FieldKind;
use crate::test_utils::build;
use crate::{Instruction, RoundingMode, Type, Value};

/// Builds an instruction of `name` with the given type, rounding mode and
/// flag.
fn sample(
    name: &str,
    kind: Type,
    rounding: RoundingMode,
    sat: bool,
) -> Result<Instruction, Box<dyn std::error::Error>> {
    let operand = if name == "add" {
        ("rs2", Value::Register(42))
    } else {
        ("imm", Value::Immediate(0xdead_beef))
    };

    build(
        name,
        &[
            ("type", Value::Type(kind)),
            ("rounding", Value::Rounding(rounding)),
            ("sat", Value::Flag(sat)),
            ("rd", Value::Register(63)),
            ("rs1", Value::Register(17)),
            operand,
        ],
    )
}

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
fn every_type_rounding_and_flag_survives_the_text() -> TestResult {
    for kind in Type::ALL.iter().copied() {
        for rounding in RoundingMode::ALL.iter().copied() {
            for sat in [false, true] {
                for name in ["add", "addi"] {
                    let instruction = sample(name, kind, rounding, sat)?;
                    let text = asm::text(&instruction);
                    let assembled = asm::assemble(&text)?;

                    assert_eq!(
                        assembled.len(),
                        1,
                        "the text {text:?} of {kind:?} {rounding:?} {sat}"
                    );
                    assert_eq!(
                        assembled[0].word(),
                        instruction.word(),
                        "the text {text:?}"
                    );

                    // The default rounding mode and flag stay out of the
                    // canonical text.
                    assert!(
                        text.starts_with(&format!(
                            "{name}.gpr.{}",
                            kind.name()
                        )),
                        "the text {text:?} of {kind:?}"
                    );
                    assert!(
                        !text.contains(".none"),
                        "the text {text:?} writes the default rounding mode"
                    );
                    assert_eq!(
                        text.contains(&format!(".{}", rounding.name())),
                        rounding != RoundingMode::None,
                        "the text {text:?} of {rounding:?}"
                    );
                    assert_eq!(
                        text.contains(".sat"),
                        sat,
                        "the text {text:?} of a flag that is {sat}"
                    );
                }
            }
        }
    }

    Ok(())
}

#[test]
fn the_modifiers_follow_the_order_of_the_template() -> TestResult {
    // The type, then the rounding mode, then the flag: `{type}{rounding}{sat}`.
    let instruction = sample("add", Type::F16, RoundingMode::Rmm, true)?;

    assert_eq!(asm::text(&instruction), "add.gpr.f16.rmm.sat r63, r17, r42");

    Ok(())
}

#[test]
fn immediates_read_as_decimal_or_hexadecimal() -> TestResult {
    // The text of the immediate, then the value it states.
    let cases = [
        ("0", 0x0000_0000),
        ("1", 0x0000_0001),
        ("10", 0x0000_000a),
        ("-1", 0xffff_ffff),
        ("-2", 0xffff_fffe),
        ("-2147483648", 0x8000_0000),
        ("2147483647", 0x7fff_ffff),
        ("2147483648", 0x8000_0000),
        ("4294967295", 0xffff_ffff),
        ("0x0", 0x0000_0000),
        ("0x7f", 0x0000_007f),
        ("0xdeadbeef", 0xdead_beef),
        ("0xFFFFFFFF", 0xffff_ffff),
        ("0x00000001", 0x0000_0001),
    ];

    for (written, value) in cases {
        let source = format!("addi.gpr.u64 r1, r2, {written}");
        let instructions = asm::assemble(&source)?;

        assert_eq!(
            instructions.len(),
            1,
            "{source:?} did not assemble to one instruction"
        );
        assert_eq!(
            instructions[0].immediate_of("imm"),
            Some(value),
            "the immediate of {source:?}"
        );
        assert_eq!(
            asm::text(&instructions[0]),
            format!("addi.gpr.u64 r1, r2, 0x{value:08x}"),
            "the text of {source:?}"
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

/// Asserts that `source` fails to assemble, with the error at `line` and
/// `column`.
fn assert_error(
    source: &str,
    line: usize,
    column: usize,
    kind: &Kind,
) -> TestResult {
    let error = asm::assemble(source).err().ok_or_else(
        || -> Box<dyn std::error::Error> {
            format!("{source:?} assembled").into()
        },
    )?;

    assert_eq!(
        (error.line(), error.column()),
        (line, column),
        "the place of the error of {source:?}: {error}"
    );
    assert_eq!(error.kind(), kind, "the error of {source:?}");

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

#[test]
fn the_operand_errors_state_the_line_and_the_column() -> TestResult {
    // Source, line, column, and what is wrong with it.
    let cases = [
        ("add.gpr.u64 r1, r2", 1, 19, Kind::MissingOperand),
        ("add.gpr.u64 r1 r2, r3", 1, 16, Kind::MissingComma),
        (
            "add.gpr.u64 r1, r2, r3 extra",
            1,
            24,
            Kind::TrailingText("extra".to_owned()),
        ),
        // A comma past the last operand of the template is part of the
        // trailing text.
        (
            "add.gpr.u64 r1, r2, r3, r4",
            1,
            23,
            Kind::TrailingText(", r4".to_owned()),
        ),
        (
            "add.gpr.u64 r1, r2, r3,",
            1,
            23,
            Kind::TrailingText(",".to_owned()),
        ),
        // The mnemonic runs into the comma of the operands.
        (
            "add.gpr.u64,r1,r2,r3",
            1,
            12,
            Kind::TrailingText(",r1,r2,r3".to_owned()),
        ),
        (
            "add.gpr.u64 x1, r2, r3",
            1,
            13,
            Kind::InvalidRegister("x1".to_owned()),
        ),
        (
            "add.gpr.u64 r64, r2, r3",
            1,
            13,
            Kind::RegisterOutOfRange("r64".to_owned()),
        ),
        (
            "add.gpr.u64 r1,, r2",
            1,
            16,
            Kind::InvalidRegister(String::new()),
        ),
        ("\nadd.gpr.u64 r1, r2\n", 2, 19, Kind::MissingOperand),
    ];

    for (source, line, column, kind) in cases {
        assert_error(source, line, column, &kind)?;
    }

    Ok(())
}

#[test]
fn the_immediate_errors_state_the_line_and_the_column() -> TestResult {
    // Source, line, column, and what is wrong with it.
    let cases = [
        (
            "addi.gpr.u64 r1, r2, 0xgg",
            1,
            22,
            Kind::InvalidImmediate("0xgg".to_owned()),
        ),
        (
            "addi.gpr.u64 r1, r2, 0x",
            1,
            22,
            Kind::InvalidImmediate("0x".to_owned()),
        ),
        (
            "addi.gpr.u64 r1, r2, 1e3",
            1,
            22,
            Kind::InvalidImmediate("1e3".to_owned()),
        ),
        (
            "addi.gpr.u64 r1, r2, 4294967296",
            1,
            22,
            Kind::ImmediateOutOfRange("4294967296".to_owned()),
        ),
        (
            "addi.gpr.u64 r1, r2, -2147483649",
            1,
            22,
            Kind::ImmediateOutOfRange("-2147483649".to_owned()),
        ),
        (
            "addi.gpr.u64 r1, r2, 0x100000000",
            1,
            22,
            Kind::ImmediateOutOfRange("0x100000000".to_owned()),
        ),
        (
            "addi.gpr.u64 r1, r2, 99999999999999999999999999",
            1,
            22,
            Kind::ImmediateOutOfRange("99999999999999999999999999".to_owned()),
        ),
    ];

    for (source, line, column, kind) in cases {
        assert_error(source, line, column, &kind)?;
    }

    Ok(())
}
