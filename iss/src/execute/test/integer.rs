use super::TestResult;
use crate::execute::execute;
use crate::memory::Memory;
use crate::regs::Regs;
use isa::test_utils::{add, add_imm};
use isa::{RoundingMode, Type};

#[test]
fn integer_addition_ignores_the_rounding_mode() -> TestResult {
    let roundings = [
        RoundingMode::None,
        RoundingMode::Rne,
        RoundingMode::Rtz,
        RoundingMode::Rdn,
        RoundingMode::Rup,
        RoundingMode::Rmm,
    ];
    let i64_bits = |value: i64| u64::from_ne_bytes(value.to_ne_bytes());
    let cases = [
        (Type::U64, u64::MAX, 1_u64, 1_u32, 0_u64),
        (Type::S64, i64_bits(i64::MAX), 1, 1, i64_bits(i64::MIN)),
    ];

    for rounding in roundings {
        for (kind, lhs, rhs, imm, expected) in cases {
            let mut regs = Regs::RESET;

            regs.write_gpr(1, lhs);
            regs.write_gpr(2, rhs);

            let register_form = add(kind, rounding, false, 3, 1, 2)?;
            let immediate_form = add_imm(kind, rounding, false, 3, 1, imm)?;

            let mut memory = Memory::new();

            assert!(
                execute(&register_form, &mut regs, &mut memory).is_ok(),
                "{kind:?} {rounding:?} add (rr) failed"
            );
            assert_eq!(
                regs.read_gpr(3),
                expected,
                "{kind:?} {rounding:?} add (rr) gave the wrong result"
            );
            assert!(
                execute(&immediate_form, &mut regs, &mut memory).is_ok(),
                "{kind:?} {rounding:?} add (ri) failed"
            );
            assert_eq!(
                regs.read_gpr(3),
                expected,
                "{kind:?} {rounding:?} add (ri) gave the wrong result"
            );
        }
    }

    Ok(())
}

#[test]
fn overlapping_operands_read_the_original_values() -> TestResult {
    for (rd, rs1, rs2, expected) in
        [(1, 1, 2, 16_u64), (2, 1, 2, 16), (1, 1, 1, 14)]
    {
        let mut regs = Regs::RESET;

        regs.write_gpr(1, 7);
        regs.write_gpr(2, 9);

        let instruction =
            add(Type::U64, RoundingMode::None, false, rd, rs1, rs2)?;
        let result = execute(&instruction, &mut regs, &mut Memory::new());

        assert!(result.is_ok(), "add r{rd}, r{rs1}, r{rs2} failed");
        assert_eq!(
            regs.read_gpr(rd),
            expected,
            "add r{rd}, r{rs1}, r{rs2} gave the wrong result"
        );
    }

    for (kind, rd, rs1, lhs, imm, expected) in [
        (Type::U64, 1, 1, 10_u64, 5_u32, 15_u64),
        (Type::U64, 3, 1, 10, 0xffff_ffff, 4_294_967_305),
        (Type::S64, 1, 1, 10, 0xffff_ffff, 9),
    ] {
        let mut regs = Regs::RESET;

        regs.write_gpr(1, lhs);

        let instruction =
            add_imm(kind, RoundingMode::None, false, rd, rs1, imm)?;
        let result = execute(&instruction, &mut regs, &mut Memory::new());

        assert!(
            result.is_ok(),
            "{kind:?} add r{rd}, r{rs1}, {imm:#x} failed"
        );
        assert_eq!(
            regs.read_gpr(rd),
            expected,
            "{kind:?} add r{rd}, r{rs1}, {imm:#x} gave the wrong result"
        );
    }

    Ok(())
}

#[test]
fn s64_addition_wraps_or_saturates() -> TestResult {
    let cases = [
        (5_i64, 7_i64, false, 12_i64),
        (-5, -7, true, -12),
        (i64::MAX, 1, false, i64::MIN),
        (i64::MAX, 1, true, i64::MAX),
        (i64::MIN, -1, false, i64::MAX),
        (i64::MIN, -1, true, i64::MIN),
        (i64::MIN, i64::MAX, false, -1),
    ];

    for (lhs, rhs, sat, expected) in cases {
        let mut regs = Regs::RESET;

        let lhs_bits = u64::from_ne_bytes(lhs.to_ne_bytes());
        let rhs_bits = u64::from_ne_bytes(rhs.to_ne_bytes());

        regs.write_gpr(1, lhs_bits);
        regs.write_gpr(2, rhs_bits);

        let instruction = add(Type::S64, RoundingMode::None, sat, 3, 1, 2)?;
        let result = execute(&instruction, &mut regs, &mut Memory::new());

        assert!(result.is_ok(), "{lhs} + {rhs} (sat {sat}) failed");
        assert_eq!(
            regs.read_gpr(3),
            u64::from_ne_bytes(expected.to_ne_bytes()),
            "{lhs} + {rhs} (sat {sat}) gave the wrong result"
        );
    }

    Ok(())
}

#[test]
fn u64_addition_wraps_or_saturates() -> TestResult {
    let cases = [
        (2_u64, 3_u64, false, 5_u64),
        (u64::MAX, 1, false, 0),
        (u64::MAX, 1, true, u64::MAX),
        (u64::MAX - 1, u64::MAX, false, u64::MAX - 2),
    ];

    for (lhs, rhs, sat, expected) in cases {
        let mut regs = Regs::RESET;

        regs.write_gpr(1, lhs);
        regs.write_gpr(2, rhs);

        let instruction = add(Type::U64, RoundingMode::None, sat, 3, 1, 2)?;
        let result = execute(&instruction, &mut regs, &mut Memory::new());

        assert!(result.is_ok(), "{lhs:#x} + {rhs:#x} (sat {sat}) failed");
        assert_eq!(
            regs.read_gpr(3),
            expected,
            "{lhs:#x} + {rhs:#x} (sat {sat}) gave the wrong result"
        );
    }

    Ok(())
}

#[test]
fn u64_immediate_zero_extends_and_wraps_or_saturates() -> TestResult {
    let cases = [
        (1_u64, 1_u32, false, 2_u64),
        (0, 0xffff_ffff, false, 0xffff_ffff),
        (1, 0x8000_0000, false, 0x8000_0001),
        (u64::MAX, 0xffff_ffff, false, 0xffff_fffe),
        (u64::MAX, 0xffff_ffff, true, u64::MAX),
    ];

    for (lhs, imm, sat, expected) in cases {
        let mut regs = Regs::RESET;

        regs.write_gpr(1, lhs);

        let instruction =
            add_imm(Type::U64, RoundingMode::None, sat, 3, 1, imm)?;
        let result = execute(&instruction, &mut regs, &mut Memory::new());

        assert!(result.is_ok(), "{lhs:#x} + {imm:#x} (sat {sat}) failed");
        assert_eq!(
            regs.read_gpr(3),
            expected,
            "{lhs:#x} + {imm:#x} (sat {sat}) gave the wrong result"
        );
    }

    Ok(())
}

#[test]
fn s64_immediate_sign_extends_and_wraps_or_saturates() -> TestResult {
    let cases = [
        (0_i64, 0xffff_ffff, false, -1_i64),
        (5, 0xffff_ffff, false, 4),
        (0, 0x8000_0000, false, -2_147_483_648),
        (0, 0x7fff_ffff, false, 2_147_483_647),
        (i64::MIN, 0xffff_ffff, false, i64::MAX),
        (i64::MIN, 0xffff_ffff, true, i64::MIN),
    ];

    for (lhs, imm, sat, expected) in cases {
        let mut regs = Regs::RESET;

        regs.write_gpr(1, u64::from_ne_bytes(lhs.to_ne_bytes()));

        let instruction =
            add_imm(Type::S64, RoundingMode::None, sat, 3, 1, imm)?;
        let result = execute(&instruction, &mut regs, &mut Memory::new());

        assert!(result.is_ok(), "{lhs} + {imm:#x} (sat {sat}) failed");
        assert_eq!(
            regs.read_gpr(3),
            u64::from_ne_bytes(expected.to_ne_bytes()),
            "{lhs} + {imm:#x} (sat {sat}) gave the wrong result"
        );
    }

    Ok(())
}

fn add_result(
    kind: Type,
    sat: bool,
    lhs: u64,
    rhs: u64,
) -> Result<u64, Box<dyn std::error::Error>> {
    let mut regs = Regs::RESET;

    regs.write_gpr(1, lhs);
    regs.write_gpr(2, rhs);

    let instruction = add(kind, RoundingMode::None, sat, 3, 1, 2)?;
    let result = execute(&instruction, &mut regs, &mut Memory::new());

    assert!(
        result.is_ok(),
        "{kind:?} {lhs:#x} + {rhs:#x} (sat {sat}) failed"
    );

    Ok(regs.read_gpr(3))
}

fn add_imm_result(
    kind: Type,
    sat: bool,
    lhs: u64,
    imm: u32,
) -> Result<u64, Box<dyn std::error::Error>> {
    let mut regs = Regs::RESET;

    regs.write_gpr(1, lhs);

    let instruction = add_imm(kind, RoundingMode::None, sat, 3, 1, imm)?;
    let result = execute(&instruction, &mut regs, &mut Memory::new());

    assert!(
        result.is_ok(),
        "{kind:?} {lhs:#x} + {imm:#x} (sat {sat}) failed"
    );

    Ok(regs.read_gpr(3))
}

#[test]
fn s8_addition_reads_the_low_byte_and_sign_extends() -> TestResult {
    let cases = [
        (0x7f_u64, 1_u64, true, 0x7f_u64),
        (0x7f, 1, false, 0xffff_ffff_ffff_ff80),
        (
            0x1234_5678_9abc_de80,
            0x0001_0000_00ff,
            true,
            0xffff_ffff_ffff_ff80,
        ),
        (0x1234_5678_9abc_de80, 0x0001_0000_00ff, false, 0x7f),
    ];

    for (lhs, rhs, sat, expected) in cases {
        assert_eq!(
            add_result(Type::S8, sat, lhs, rhs)?,
            expected,
            "s8 {lhs:#x} + {rhs:#x} (sat {sat}) gave the wrong result"
        );
    }

    Ok(())
}

#[test]
fn s8_immediate_reads_the_low_byte_and_sign_extends() -> TestResult {
    let cases = [
        (0x7f_u64, 1_u32, true, 0x7f_u64),
        (0x7f, 1, false, 0xffff_ffff_ffff_ff80),
        // `0x0000_00ff` is read as the low byte `0xff`, i.e. -1.
        (0x7f, 0x0000_00ff, false, 0x7e),
        (
            0xffff_ffff_ffff_ff80,
            0xffff_ffff,
            true,
            0xffff_ffff_ffff_ff80,
        ),
        (0xffff_ffff_ffff_ff80, 0xffff_ffff, false, 0x7f),
    ];

    for (lhs, imm, sat, expected) in cases {
        assert_eq!(
            add_imm_result(Type::S8, sat, lhs, imm)?,
            expected,
            "s8 {lhs:#x} + {imm:#x} (sat {sat}) gave the wrong result"
        );
    }

    Ok(())
}

#[test]
fn u8_addition_reads_the_low_byte_and_zero_extends() -> TestResult {
    let cases = [
        (0xabcd_ef01_2345_67ff_u64, 1_u64, false, 0_u64),
        (0xabcd_ef01_2345_6700, 1, true, 1),
    ];

    for (lhs, rhs, sat, expected) in cases {
        assert_eq!(
            add_result(Type::U8, sat, lhs, rhs)?,
            expected,
            "u8 {lhs:#x} + {rhs:#x} (sat {sat}) gave the wrong result"
        );
    }

    let cases = [
        (0x00ff_u64, 0xffff_ffff_u32, false, 0xfe_u64),
        (0x00ff, 0xffff_ffff, true, 0xff),
    ];

    for (lhs, imm, sat, expected) in cases {
        assert_eq!(
            add_imm_result(Type::U8, sat, lhs, imm)?,
            expected,
            "u8 {lhs:#x} + {imm:#x} (sat {sat}) gave the wrong result"
        );
    }

    Ok(())
}

#[test]
fn s16_addition_reads_the_low_halfword_and_sign_extends() -> TestResult {
    let cases = [
        (0x7fff_u64, 1_u64, false, 0xffff_ffff_ffff_8000_u64),
        (0x7fff, 1, true, 0x7fff),
        (
            0xffff_ffff_ffff_8000,
            0xffff_ffff_ffff_ffff,
            true,
            0xffff_ffff_ffff_8000,
        ),
        (0xdead_beef_ffff_8000, 0xffff_ffff_ffff_ffff, false, 0x7fff),
    ];

    for (lhs, rhs, sat, expected) in cases {
        assert_eq!(
            add_result(Type::S16, sat, lhs, rhs)?,
            expected,
            "s16 {lhs:#x} + {rhs:#x} (sat {sat}) gave the wrong result"
        );
    }

    let cases = [
        (0x8000_u64, 0xffff_u32, true, 0xffff_ffff_ffff_8000_u64),
        (0x8000, 0xffff, false, 0x7fff),
        (0x7fff, 1, true, 0x7fff),
        (0x7fff, 1, false, 0xffff_ffff_ffff_8000),
    ];

    for (lhs, imm, sat, expected) in cases {
        assert_eq!(
            add_imm_result(Type::S16, sat, lhs, imm)?,
            expected,
            "s16 {lhs:#x} + {imm:#x} (sat {sat}) gave the wrong result"
        );
    }

    Ok(())
}

#[test]
fn u16_addition_reads_the_low_halfword_and_zero_extends() -> TestResult {
    let cases = [
        (0xffff_u64, 0xffff_u64, false, 0xfffe_u64),
        (0x1234_5678_9abc_0000, 1, true, 1),
        (0xffff_ffff_0000_ffff, 1, false, 0),
    ];

    for (lhs, rhs, sat, expected) in cases {
        assert_eq!(
            add_result(Type::U16, sat, lhs, rhs)?,
            expected,
            "u16 {lhs:#x} + {rhs:#x} (sat {sat}) gave the wrong result"
        );
    }

    let cases = [
        (0xffff_u64, 0x0001_0001_u32, false, 0_u64),
        (0xffff, 0x0001_0001, true, 0xffff),
    ];

    for (lhs, imm, sat, expected) in cases {
        assert_eq!(
            add_imm_result(Type::U16, sat, lhs, imm)?,
            expected,
            "u16 {lhs:#x} + {imm:#x} (sat {sat}) gave the wrong result"
        );
    }

    Ok(())
}

#[test]
fn s32_addition_reads_the_low_word_and_sign_extends() -> TestResult {
    let cases = [
        (0x7fff_ffff_u64, 1_u64, false, 0xffff_ffff_8000_0000_u64),
        (0x7fff_ffff, 1, true, 0x7fff_ffff),
        (0xdead_beef_8000_0000, 0x8000_0000, false, 0),
        (0x8000_0000, 0x8000_0000, true, 0xffff_ffff_8000_0000),
    ];

    for (lhs, rhs, sat, expected) in cases {
        assert_eq!(
            add_result(Type::S32, sat, lhs, rhs)?,
            expected,
            "s32 {lhs:#x} + {rhs:#x} (sat {sat}) gave the wrong result"
        );
    }

    let cases = [
        (
            0xdead_beef_7fff_ffff,
            1_u32,
            false,
            0xffff_ffff_8000_0000_u64,
        ),
        (0x7fff_ffff, 1, true, 0x7fff_ffff),
        (0, 0xffff_ffff, false, 0xffff_ffff_ffff_ffff),
    ];

    for (lhs, imm, sat, expected) in cases {
        assert_eq!(
            add_imm_result(Type::S32, sat, lhs, imm)?,
            expected,
            "s32 {lhs:#x} + {imm:#x} (sat {sat}) gave the wrong result"
        );
    }

    Ok(())
}

#[test]
fn u32_addition_reads_the_low_word_and_zero_extends() -> TestResult {
    let cases = [
        (0xffff_ffff_u64, 1_u64, false, 0_u64),
        (0x1234_5678_0000_0000, 1, true, 1),
        (0x1234_5678_ffff_ffff, 2, false, 1),
    ];

    for (lhs, rhs, sat, expected) in cases {
        assert_eq!(
            add_result(Type::U32, sat, lhs, rhs)?,
            expected,
            "u32 {lhs:#x} + {rhs:#x} (sat {sat}) gave the wrong result"
        );
    }

    let cases = [
        (2_u64, 0xffff_ffff_u32, false, 1_u64),
        (2, 0xffff_ffff, true, 0xffff_ffff),
    ];

    for (lhs, imm, sat, expected) in cases {
        assert_eq!(
            add_imm_result(Type::U32, sat, lhs, imm)?,
            expected,
            "u32 {lhs:#x} + {imm:#x} (sat {sat}) gave the wrong result"
        );
    }

    Ok(())
}
