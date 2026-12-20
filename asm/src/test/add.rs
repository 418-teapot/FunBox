use isa::{RoundingMode, Type};

use super::{AddForm, TestResult, assert_error, sample};
use crate::{SourceErrorKind as Kind, assemble, disassemble, text};

#[test]
fn add_rejects_bool_type_in_rr_and_ri() -> TestResult {
    let cases = [
        (
            "r1 = add r2, r3 : bool",
            19,
            Kind::UnsupportedType("bool".to_owned()),
        ),
        (
            "r1 = add.sat r2, r3 : bool",
            23,
            Kind::UnsupportedType("bool".to_owned()),
        ),
        (
            "r1 = add r2, 0x1 : bool",
            20,
            Kind::UnsupportedType("bool".to_owned()),
        ),
        (
            "r1 = add.rne r2, 0x1 : bool",
            24,
            Kind::UnsupportedType("bool".to_owned()),
        ),
    ];

    for (source, column, kind) in cases {
        assert_error(source, 1, column, &kind)?;
    }

    Ok(())
}

#[test]
fn integer_add_forbids_rounding_and_allows_optional_sat() -> TestResult {
    for ty in Type::ALL.iter().copied().filter(|ty| ty.is_integer()) {
        for sat in ["", ".sat"] {
            let reg_text = format!("r1 = add{sat} r2, r3 : {}", ty.name());
            let reg_inst = assemble(&reg_text)?;
            assert_eq!(text(&reg_inst[0]), reg_text);

            let imm_text =
                format!("r1 = add{sat} r2, 0x00000001 : {}", ty.name());
            let imm_inst = assemble(&imm_text)?;
            assert_eq!(text(&imm_inst[0]), imm_text);
        }
    }

    for mode in RoundingMode::ALL
        .iter()
        .copied()
        .filter(|mode| *mode != RoundingMode::None)
    {
        for sat in ["", ".sat"] {
            let rr = format!("r1 = add.{}{sat} r2, r3 : u64", mode.name());
            assert_error(
                &rr,
                1,
                10,
                &Kind::UnsupportedRounding(mode.name().to_owned()),
            )?;

            let ri = format!("r1 = add.{}{sat} r2, 0x1 : s8", mode.name());
            assert_error(
                &ri,
                1,
                10,
                &Kind::UnsupportedRounding(mode.name().to_owned()),
            )?;
        }
    }

    Ok(())
}

#[test]
fn float_add_requires_rounding_and_allows_optional_sat() -> TestResult {
    let float_types: Vec<Type> = Type::ALL
        .iter()
        .copied()
        .filter(|ty| ty.is_float())
        .collect();
    assert_eq!(float_types.len(), 12);

    for ty in float_types {
        for mode in RoundingMode::ALL
            .iter()
            .copied()
            .filter(|mode| *mode != RoundingMode::None)
        {
            for sat in ["", ".sat"] {
                let reg_text = format!(
                    "r1 = add.{}{sat} r2, r3 : {}",
                    mode.name(),
                    ty.name()
                );
                let reg_inst = assemble(&reg_text)?;
                assert_eq!(text(&reg_inst[0]), reg_text);

                let imm_text = format!(
                    "r1 = add.{}{sat} r2, 0x3f800000 : {}",
                    mode.name(),
                    ty.name()
                );
                let imm_inst = assemble(&imm_text)?;
                assert_eq!(text(&imm_inst[0]), imm_text);
            }
        }

        for sat in ["", ".sat"] {
            let rr = format!("r1 = add{sat} r2, r3 : {}", ty.name());
            assert_error(
                &rr,
                1,
                9,
                &Kind::Expected("a rounding mode".to_owned()),
            )?;

            let ri = format!("r1 = add{sat} r2, 0x3f800000 : {}", ty.name());
            assert_error(
                &ri,
                1,
                9,
                &Kind::Expected("a rounding mode".to_owned()),
            )?;
        }
    }

    Ok(())
}

#[test]
fn add_accepts_unordered_modifiers_and_rejects_duplicates() -> TestResult {
    let rr = assemble("r1 = add.sat.rne r2, r3 : f32")?;
    assert_eq!(text(&rr[0]), "r1 = add.rne.sat r2, r3 : f32");
    assert_eq!(disassemble(&rr), "r1 = add.rne.sat r2, r3 : f32\n");

    let ri = assemble("r1 = add.sat.rne r2, 0x1 : f32")?;
    assert_eq!(text(&ri[0]), "r1 = add.rne.sat r2, 0x00000001 : f32");

    let dup_cases = [
        (
            "r1 = add.sat.sat r2, r3 : u64",
            1,
            13,
            Kind::DuplicateModifier(".sat".to_owned()),
        ),
        (
            "r1 = add.rne.rtz r2, r3 : f32",
            1,
            13,
            Kind::DuplicateModifier(".rtz".to_owned()),
        ),
        (
            "r1 = add.rne.sat.rne r2, r3 : f32",
            1,
            17,
            Kind::DuplicateModifier(".rne".to_owned()),
        ),
    ];

    for (source, line, column, kind) in dup_cases {
        assert_error(source, line, column, &kind)?;
    }

    Ok(())
}

#[test]
fn add_syntax_and_trailing_errors_preserve_diagnostics() -> TestResult {
    let cases = [
        ("r1 = add r2", 1, 12, Kind::MissingOperand),
        ("r1 = add r2 r3 : u64", 1, 13, Kind::MissingComma),
        ("r1 = add ,, r3 : u64", 1, 10, Kind::MissingOperand),
        ("r1 = add r2,, r3 : u64", 1, 13, Kind::MissingOperand),
        ("\nr1 = add r2\n", 2, 12, Kind::MissingOperand),
        (
            "\nr1 = add.sat r2, r3 : f16\n",
            2,
            9,
            Kind::Expected("a rounding mode".to_owned()),
        ),
        (
            "r1 = add r2, 0x10 : u64,",
            1,
            24,
            Kind::TrailingText(",".to_owned()),
        ),
        (
            "r1 = add r2, r3 : u64 extra",
            1,
            23,
            Kind::TrailingText("extra".to_owned()),
        ),
        (
            "r1 = add r2, r3 : u64, r4",
            1,
            22,
            Kind::TrailingText(", r4".to_owned()),
        ),
        (
            "r1 = add,r2,r3 : u64",
            1,
            9,
            Kind::TrailingText(",r2,r3 : u64".to_owned()),
        ),
        (
            "@p0 r1 = add r2, 0x10 : u64",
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

#[test]
fn add_operand_and_immediate_errors_preserve_diagnostics() -> TestResult {
    let cases = [
        (
            "x1 = add r2, r3 : u64",
            1,
            1,
            Kind::InvalidRegister("x1".to_owned()),
        ),
        (
            "r1 = add x2, r3 : u64",
            1,
            10,
            Kind::InvalidRegister("x2".to_owned()),
        ),
        (
            "r1 = add p0, r3 : u64",
            1,
            10,
            Kind::InvalidRegister("p0".to_owned()),
        ),
        (
            "r1 = add r2, p0 : u64",
            1,
            14,
            Kind::InvalidRegister("p0".to_owned()),
        ),
        (
            "r1 = add r2, pt : u64",
            1,
            14,
            Kind::InvalidRegister("pt".to_owned()),
        ),
        (
            "r1 = add r64, r3 : u64",
            1,
            10,
            Kind::RegisterOutOfRange("r64".to_owned()),
        ),
        (
            "r1 = add r2, r64 : u64",
            1,
            14,
            Kind::RegisterOutOfRange("r64".to_owned()),
        ),
        (
            "r1 = add r2, r99999999999999999999999999 : u64",
            1,
            14,
            Kind::RegisterOutOfRange("r99999999999999999999999999".to_owned()),
        ),
        (
            "r1 = add r2, 0xgg : u64",
            1,
            14,
            Kind::InvalidImmediate("0xgg".to_owned()),
        ),
        (
            "r1 = add r2, 0x : u64",
            1,
            14,
            Kind::InvalidImmediate("0x".to_owned()),
        ),
        (
            "r1 = add r2, foo : u64",
            1,
            14,
            Kind::InvalidImmediate("foo".to_owned()),
        ),
        (
            "r1 = add r2, 1e3 : u64",
            1,
            14,
            Kind::InvalidImmediate("1e3".to_owned()),
        ),
        (
            "r1 = add r2, 4294967296 : u64",
            1,
            14,
            Kind::ImmediateOutOfRange("4294967296".to_owned()),
        ),
        (
            "r1 = add r2, -2147483649 : u64",
            1,
            14,
            Kind::ImmediateOutOfRange("-2147483649".to_owned()),
        ),
        (
            "r1 = add r2, 0x100000000 : u64",
            1,
            14,
            Kind::ImmediateOutOfRange("0x100000000".to_owned()),
        ),
    ];

    for (source, line, column, kind) in cases {
        assert_error(source, line, column, &kind)?;
    }

    Ok(())
}

#[test]
fn raw_invalid_add_disassembles_without_panic() -> TestResult {
    let cases = [
        (
            AddForm::Register,
            Type::Bool,
            RoundingMode::None,
            false,
            "r63 = add r17, r42 : bool",
        ),
        (
            AddForm::Immediate,
            Type::U64,
            RoundingMode::Rne,
            true,
            "r63 = add.rne.sat r17, 0xdeadbeef : u64",
        ),
        (
            AddForm::Register,
            Type::F32,
            RoundingMode::None,
            false,
            "r63 = add r17, r42 : f32",
        ),
    ];

    for (form, ty, rounding, sat, expected) in cases {
        let word = sample(form, ty, rounding, sat)?.word();
        let decoded = isa::decode(word)?;
        assert_eq!(text(&decoded), expected);
    }

    Ok(())
}

#[test]
fn immediates_read_as_decimal_or_hexadecimal() -> TestResult {
    let imm_cases = [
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

    for (written, value) in imm_cases {
        let source = format!("r1 = add r2, {written} : u64");
        let instructions = assemble(&source)?;
        assert_eq!(instructions.len(), 1);
        assert_eq!(instructions[0].immediate_of("imm"), Some(value));
        assert_eq!(
            text(&instructions[0]),
            format!("r1 = add r2, 0x{value:08x} : u64")
        );
    }

    Ok(())
}
