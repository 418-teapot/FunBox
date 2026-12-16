use crate::asm::cursor::Cursor;
use crate::asm::template::{Mismatch, Template};
use crate::asm::{self, SourceErrorKind as Kind};
use crate::test::{AddForm, PREDICATED_OP, TestResult, assert_error, sample};
use crate::{Instruction, PREDICATE_TRUE, RoundingMode, Type};

fn read(source: &str) -> Result<Instruction, Mismatch> {
    let template = Template::new(&PREDICATED_OP);
    let mut cursor = Cursor::new(source);

    cursor.skip_blanks();
    template.read_after_lead(&mut cursor, None)
}

fn assembled(source: &str) -> Result<Instruction, Box<dyn std::error::Error>> {
    read(source).map_err(|(position, kind)| -> Box<dyn std::error::Error> {
        format!("1:{}: {kind}", position + 1).into()
    })
}

fn failure(source: &str) -> Result<Mismatch, Box<dyn std::error::Error>> {
    match read(source) {
        Ok(_) => Err(format!("{source:?} assembled").into()),
        Err(error) => Ok(error),
    }
}

fn write(instruction: &Instruction) -> String {
    Template::new(&PREDICATED_OP).write(instruction)
}

#[test]
fn every_type_rounding_and_flag_survives_the_text() -> TestResult {
    for kind in Type::ALL.iter().copied() {
        for rounding in RoundingMode::ALL.iter().copied() {
            for sat in [false, true] {
                for form in [AddForm::Register, AddForm::Immediate] {
                    let instruction = sample(form, kind, rounding, sat)?;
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
                        text.starts_with(&format!("add.gpr.{}", kind.name())),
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
    let instruction =
        sample(AddForm::Register, Type::F16, RoundingMode::Rmm, true)?;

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
        let source = format!("add.gpr.u64 r1, r2, {written}");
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
            format!("add.gpr.u64 r1, r2, 0x{value:08x}"),
            "the text of {source:?}"
        );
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
        // A predicate is no operand of a general-purpose register field.
        (
            "add.gpr.u64 p0, r2, r3",
            1,
            13,
            Kind::InvalidRegister("p0".to_owned()),
        ),
        (
            "add.gpr.u64 r64, r2, r3",
            1,
            13,
            Kind::RegisterOutOfRange("r64".to_owned()),
        ),
        (
            "add.gpr.u64 r99999999999999999999999999, r2, r3",
            1,
            13,
            Kind::RegisterOutOfRange("r99999999999999999999999999".to_owned()),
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
            "add.gpr.u64 r1, r2, 0xgg",
            1,
            21,
            Kind::InvalidImmediate("0xgg".to_owned()),
        ),
        (
            "add.gpr.u64 r1, r2, 0x",
            1,
            21,
            Kind::InvalidImmediate("0x".to_owned()),
        ),
        (
            "add.gpr.u64 r1, r2, 1e3",
            1,
            21,
            Kind::InvalidImmediate("1e3".to_owned()),
        ),
        (
            "add.gpr.u64 r1, r2, 4294967296",
            1,
            21,
            Kind::ImmediateOutOfRange("4294967296".to_owned()),
        ),
        (
            "add.gpr.u64 r1, r2, -2147483649",
            1,
            21,
            Kind::ImmediateOutOfRange("-2147483649".to_owned()),
        ),
        (
            "add.gpr.u64 r1, r2, 0x100000000",
            1,
            21,
            Kind::ImmediateOutOfRange("0x100000000".to_owned()),
        ),
        (
            "add.gpr.u64 r1, r2, 99999999999999999999999999",
            1,
            21,
            Kind::ImmediateOutOfRange("99999999999999999999999999".to_owned()),
        ),
    ];

    for (source, line, column, kind) in cases {
        assert_error(source, line, column, &kind)?;
    }

    Ok(())
}

#[test]
fn predicate_operands_read_and_write_their_canonical_text() -> TestResult {
    let cases: [(&str, usize, usize); 3] = [
        ("predicated p0, r0", 0, 0),
        ("predicated p6, r42", 6, 42),
        ("predicated pt, r63", PREDICATE_TRUE, 63),
    ];

    for (text, predicate, register) in cases {
        let instruction = assembled(text)?;

        assert_eq!(
            instruction.predicate_of("pd"),
            Some(predicate),
            "the predicate of {text:?}"
        );
        assert_eq!(
            instruction.gpr_of("rs1"),
            Some(register),
            "the register of {text:?}"
        );
        assert_eq!(write(&instruction), text, "the text of {text:?}");
    }

    Ok(())
}

#[test]
fn the_predicate_operand_errors_state_the_column() -> TestResult {
    // Source, and what is wrong with it. The operand starts at the
    // twelfth column.
    let cases: [(&str, Kind); 4] = [
        (
            "predicated p7, r0",
            Kind::RegisterOutOfRange("p7".to_owned()),
        ),
        (
            "predicated p99999999999999999999999999, r0",
            Kind::RegisterOutOfRange("p99999999999999999999999999".to_owned()),
        ),
        ("predicated r1, r0", Kind::InvalidRegister("r1".to_owned())),
        ("predicated pd, r0", Kind::InvalidRegister("pd".to_owned())),
    ];

    for (source, expected) in cases {
        let (position, kind) = failure(source)?;

        assert_eq!(position + 1, 12, "the column of {source:?}");
        assert_eq!(kind, expected, "the error of {source:?}");
    }

    Ok(())
}

#[test]
fn add_overloads_report_precise_errors_for_third_operand_and_trailing_text()
-> TestResult {
    let cases = [
        (
            "add.gpr.u64 r1, r2, r64",
            1,
            21,
            Kind::RegisterOutOfRange("r64".to_owned()),
        ),
        (
            "add.gpr.u64 r1, r2, r99999999999999999999999999",
            1,
            21,
            Kind::RegisterOutOfRange("r99999999999999999999999999".to_owned()),
        ),
        (
            "add.gpr.u64 r1, r2, p0",
            1,
            21,
            Kind::InvalidRegister("p0".to_owned()),
        ),
        (
            "add.gpr.u64 r1, r2, pt",
            1,
            21,
            Kind::InvalidRegister("pt".to_owned()),
        ),
        (
            "add.gpr.u64 r1, r2, 0xgg",
            1,
            21,
            Kind::InvalidImmediate("0xgg".to_owned()),
        ),
        (
            "add.gpr.u64 r1, r2, foo",
            1,
            21,
            Kind::InvalidImmediate("foo".to_owned()),
        ),
        (
            "add.gpr.u64 r1, r2, 4294967296",
            1,
            21,
            Kind::ImmediateOutOfRange("4294967296".to_owned()),
        ),
        (
            "add.gpr.u64 r1, r2, -2147483649",
            1,
            21,
            Kind::ImmediateOutOfRange("-2147483649".to_owned()),
        ),
        (
            "add.gpr.u64 r1, r2, 0x10,",
            1,
            25,
            Kind::TrailingText(",".to_owned()),
        ),
        (
            "add.gpr.u64 r1, r2, 0x10 extra",
            1,
            26,
            Kind::TrailingText("extra".to_owned()),
        ),
        (
            "@p0 add.gpr.u64 r1, r2, 0x10",
            1,
            1,
            Kind::UnexpectedPredicate("add".to_owned()),
        ),
    ];

    for (source, line, column, kind) in cases {
        assert_error(source, line, column, &kind)?;
    }

    Ok(())
}
