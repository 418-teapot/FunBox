use isa::test_utils::{cmp, cmp_imm};
use isa::{Condition, PREDICATE_TRUE, Type};

use super::TestResult;
use crate::execute::{Effect, ExecuteError, Writeback, execute};
use crate::memory::Memory;
use crate::regs::Regs;

#[derive(Clone, Copy)]
enum Relation {
    Less,
    Equal,
    Greater,
    Unordered,
}

fn expected_for(cond: Condition, rel: Relation) -> bool {
    matches!(
        (cond, rel),
        (Condition::True, _)
            | (Condition::Oeq, Relation::Equal)
            | (Condition::Ogt, Relation::Greater)
            | (Condition::Oge, Relation::Greater | Relation::Equal)
            | (Condition::Olt, Relation::Less)
            | (Condition::Ole, Relation::Less | Relation::Equal)
            | (Condition::One, Relation::Less | Relation::Greater)
            | (
                Condition::Ord,
                Relation::Less | Relation::Equal | Relation::Greater,
            )
            | (Condition::Uno, Relation::Unordered)
            | (Condition::Ueq, Relation::Unordered | Relation::Equal)
            | (Condition::Ugt, Relation::Unordered | Relation::Greater)
            | (
                Condition::Uge,
                Relation::Unordered | Relation::Greater | Relation::Equal,
            )
            | (Condition::Ult, Relation::Unordered | Relation::Less)
            | (
                Condition::Ule,
                Relation::Unordered | Relation::Less | Relation::Equal,
            )
            | (
                Condition::Une,
                Relation::Unordered | Relation::Less | Relation::Greater,
            )
    )
}

fn run_cmp_rr(
    kind: Type,
    cond: Condition,
    pd: usize,
    lhs: u64,
    rhs: u64,
) -> Result<(Effect, Regs), Box<dyn std::error::Error>> {
    let mut regs = Regs::RESET;
    regs.write_gpr(1, lhs);
    regs.write_gpr(2, rhs);
    let inst = cmp(kind, cond, pd, 1, 2)?;
    let effect = execute(&inst, &mut regs, &mut Memory::new())?;
    Ok((effect, regs))
}

fn run_cmp_ri(
    kind: Type,
    cond: Condition,
    pd: usize,
    lhs: u64,
    imm: u32,
) -> Result<(Effect, Regs), Box<dyn std::error::Error>> {
    let mut regs = Regs::RESET;
    regs.write_gpr(1, lhs);
    let inst = cmp_imm(kind, cond, pd, 1, imm)?;
    let effect = execute(&inst, &mut regs, &mut Memory::new())?;
    Ok((effect, regs))
}

fn assert_float_relation(
    kind: Type,
    lhs: u64,
    rhs: u64,
    rel: Relation,
) -> TestResult {
    for cond in Condition::ALL.iter().copied() {
        let expected = expected_for(cond, rel);
        let (eff, regs) = run_cmp_rr(kind, cond, 2, lhs, rhs)?;
        assert_eq!(
            eff,
            Effect {
                writeback: Some(Writeback::Predicate {
                    register: 2,
                    value: expected,
                }),
                memory: None,
            },
            "{kind:?} {cond:?} ({lhs:#x}, {rhs:#x}) RR effect"
        );
        assert_eq!(
            regs.read_predicate(2),
            expected,
            "{kind:?} {cond:?} ({lhs:#x}, {rhs:#x}) RR pred"
        );

        if let Ok(imm) = u32::try_from(rhs) {
            let (eff_ri, regs_ri) = run_cmp_ri(kind, cond, 3, lhs, imm)?;
            assert_eq!(
                eff_ri,
                Effect {
                    writeback: Some(Writeback::Predicate {
                        register: 3,
                        value: expected,
                    }),
                    memory: None,
                },
                "{kind:?} {cond:?} ({lhs:#x}, {imm:#x}) RI effect"
            );
            assert_eq!(regs_ri.read_predicate(3), expected);
        }
    }
    Ok(())
}

#[test]
fn integer_cmp_covers_all_eight_types_truncation_and_immediate_extension()
-> TestResult {
    let int_conds = [
        Condition::Oeq,
        Condition::Ogt,
        Condition::Oge,
        Condition::Olt,
        Condition::Ole,
        Condition::One,
    ];

    let reg_cases = [
        // (type, lhs, rhs, relation)
        (Type::U64, u64::MAX, 0_u64, Relation::Greater),
        (Type::U64, 42, 42, Relation::Equal),
        (Type::U64, 10, 20, Relation::Less),
        (Type::S64, u64::MAX, 0, Relation::Less),
        (
            Type::S64,
            i64::MIN.cast_unsigned(),
            i64::MAX.cast_unsigned(),
            Relation::Less,
        ),
        (Type::S64, 0x1234, 0x1234, Relation::Equal),
        // High 32 bits ignored for u32/s32.
        (
            Type::U32,
            0xdead_0000_0005,
            0xbeef_0000_0005,
            Relation::Equal,
        ),
        (Type::U32, 0x0000_0000_8000_0000, 1, Relation::Greater),
        (Type::S32, 0x0000_0000_8000_0000, 1, Relation::Less),
        (
            Type::S32,
            0xdead_0000_ffff_ffff,
            0xbeef_0000_ffff_ffff,
            Relation::Equal,
        ),
        // High 48 bits ignored for u16/s16.
        (Type::U16, 0x1234_0000_ffff_8000, 0x0001, Relation::Greater),
        (Type::S16, 0x1234_0000_ffff_8000, 0x0001, Relation::Less),
        (Type::S16, 0xffff_0005, 0x0000_0005, Relation::Equal),
        // High 56 bits ignored for u8/s8.
        (Type::U8, 0xdead_beef_0000_0100, 0x00, Relation::Equal),
        (Type::U8, 0x0080, 0x007f, Relation::Greater),
        (Type::S8, 0x0180, 0x007f, Relation::Less),
    ];

    for (kind, lhs, rhs, rel) in reg_cases {
        for cond in int_conds {
            let expected = expected_for(cond, rel);
            let (eff, regs) = run_cmp_rr(kind, cond, 0, lhs, rhs)?;
            assert_eq!(
                eff,
                Effect {
                    writeback: Some(Writeback::Predicate {
                        register: 0,
                        value: expected,
                    }),
                    memory: None,
                },
                "{kind:?} {cond:?} ({lhs:#x}, {rhs:#x})"
            );
            assert_eq!(regs.read_predicate(0), expected);
        }
    }

    let imm_cases = [
        // u64 zero-extends imm; s64 sign-extends imm.
        (Type::U64, u64::MAX, 0xffff_ffff_u32, Relation::Greater),
        (Type::U64, 0xffff_ffff, 0xffff_ffff, Relation::Equal),
        (Type::S64, u64::MAX, 0xffff_ffff, Relation::Equal),
        (Type::S64, 0, 0xffff_ffff, Relation::Greater),
        (
            Type::S64,
            i64::MIN.cast_unsigned(),
            0x8000_0000,
            Relation::Less,
        ),
        // Sub-64-bit signed/unsigned immediate truncation.
        (
            Type::S32,
            0xffff_ffff_ffff_ffff,
            0xffff_ffff,
            Relation::Equal,
        ),
        (Type::U32, 10, 0xffff_ffff, Relation::Less),
        (Type::S16, 1, 0xffff_ffff, Relation::Greater),
        (Type::U16, 0x1234, 0xffff_1234, Relation::Equal),
        (Type::S8, 1, 0xffff_ffff, Relation::Greater),
        (Type::S8, 0, 0x0000_0080, Relation::Greater),
        (Type::U8, 5, 0xffff_ff05, Relation::Equal),
    ];

    for (kind, lhs, imm, rel) in imm_cases {
        for cond in int_conds {
            let expected = expected_for(cond, rel);
            let (eff, regs) = run_cmp_ri(kind, cond, 4, lhs, imm)?;
            assert_eq!(
                eff.writeback,
                Some(Writeback::Predicate {
                    register: 4,
                    value: expected,
                })
            );
            assert_eq!(regs.read_predicate(4), expected);
        }
    }

    Ok(())
}

#[test]
fn writing_pt_discards_writeback_and_keeps_pt_true() -> TestResult {
    let mut regs = Regs::RESET;
    regs.write_gpr(1, 10);
    regs.write_gpr(2, 20);
    let reference = regs.clone();

    // `10 == 20` is false, yet `pt` must remain `true` and emit no writeback.
    let inst = cmp(Type::U64, Condition::Oeq, PREDICATE_TRUE, 1, 2)?;
    let effect = execute(&inst, &mut regs, &mut Memory::new())?;

    assert_eq!(
        effect,
        Effect {
            writeback: None,
            memory: None,
        }
    );
    assert_eq!(regs, reference);
    assert!(regs.read_predicate(PREDICATE_TRUE));

    // Also test overwriting a writable predicate from true -> false.
    regs.write_predicate(5, true);
    let inst_p5 = cmp(Type::U64, Condition::Oeq, 5, 1, 2)?;
    let effect_p5 = execute(&inst_p5, &mut regs, &mut Memory::new())?;
    assert_eq!(
        effect_p5.writeback,
        Some(Writeback::Predicate {
            register: 5,
            value: false,
        })
    );
    assert!(!regs.read_predicate(5));

    Ok(())
}

#[test]
fn integer_cmp_rejects_unsupported_conditions_and_bool_rejects_all()
-> TestResult {
    let unsupported_int_conds = [
        Condition::False,
        Condition::Ord,
        Condition::Uno,
        Condition::Ueq,
        Condition::Ugt,
        Condition::Uge,
        Condition::Ult,
        Condition::Ule,
        Condition::Une,
        Condition::True,
    ];

    for kind in [
        Type::U64,
        Type::S64,
        Type::U32,
        Type::S32,
        Type::U16,
        Type::S16,
        Type::U8,
        Type::S8,
    ] {
        for cond in unsupported_int_conds {
            let mut regs = Regs::RESET;
            regs.write_gpr(1, 5);
            regs.write_gpr(2, 5);
            let reference = regs.clone();

            for inst in
                [cmp(kind, cond, 0, 1, 2)?, cmp_imm(kind, cond, 0, 1, 5)?]
            {
                assert_eq!(
                    execute(&inst, &mut regs, &mut Memory::new()),
                    Err(ExecuteError::UnsupportedCondition(cond)),
                    "{kind:?} {cond:?} must fail"
                );
                assert_eq!(regs, reference);
            }
        }
    }

    for cond in Condition::ALL.iter().copied() {
        let mut regs = Regs::RESET;
        regs.write_gpr(1, 1);
        regs.write_gpr(2, 1);
        let reference = regs.clone();

        for inst in [
            cmp(Type::Bool, cond, 0, 1, 2)?,
            cmp_imm(Type::Bool, cond, 0, 1, 1)?,
        ] {
            assert_eq!(
                execute(&inst, &mut regs, &mut Memory::new()),
                Err(ExecuteError::UnsupportedType(Type::Bool)),
                "bool {cond:?} must fail"
            );
            assert_eq!(regs, reference);
        }
    }

    Ok(())
}

#[test]
fn ieee_and_tf32_float_cmp_handles_nan_zeros_subnormals_and_dirty_bits()
-> TestResult {
    // F32: +0.0 == -0.0, subnormals, +-Inf, qNaN/sNaN, high 32 dirty bits.
    assert_float_relation(
        Type::F32,
        0xdead_0000_0000_0000,
        0x8000_0000,
        Relation::Equal,
    )?;
    assert_float_relation(
        Type::F32,
        0x0000_0001,
        0x0000_0000,
        Relation::Greater,
    )?;
    assert_float_relation(Type::F32, 0x8000_0001, 0x0000_0000, Relation::Less)?;
    assert_float_relation(Type::F32, 0xff80_0000, 0x7f80_0000, Relation::Less)?;
    assert_float_relation(
        Type::F32,
        0x7fc0_0000,
        0x3f80_0000,
        Relation::Unordered,
    )?;
    assert_float_relation(
        Type::F32,
        0x7f80_0001,
        0x7f80_0001,
        Relation::Unordered,
    )?;

    // Tf32: low 13 bits and high 32 bits ignored!
    assert_float_relation(
        Type::Tf32,
        0xdead_0000_3f80_1fff,
        0x3f80_0000,
        Relation::Equal,
    )?;
    assert_float_relation(
        Type::Tf32,
        0x0000_0000,
        0x8000_1234,
        Relation::Equal,
    )?;
    // 0x7f80_0001 has payload only in ignored low 13 bits -> +Inf, not NaN!
    assert_float_relation(
        Type::Tf32,
        0x7f80_0001,
        0x3f80_0000,
        Relation::Greater,
    )?;
    // 0x7f80_2000 has bit 13 set -> NaN.
    assert_float_relation(
        Type::Tf32,
        0x7f80_2000,
        0x3f80_0000,
        Relation::Unordered,
    )?;

    // F16: +0.0 == -0.0, subnormals, +-Inf, NaN, high dirty bits.
    assert_float_relation(
        Type::F16,
        0xabcd_0000,
        0xdead_8000,
        Relation::Equal,
    )?;
    assert_float_relation(Type::F16, 0x0001, 0x8001, Relation::Greater)?;
    assert_float_relation(Type::F16, 0xfc00, 0x7c00, Relation::Less)?;
    assert_float_relation(Type::F16, 0x7e00, 0x3c00, Relation::Unordered)?;
    assert_float_relation(Type::F16, 0x7c01, 0x7c01, Relation::Unordered)?;

    // Bf16: +0.0 == -0.0, subnormals, +-Inf, NaN, high dirty bits.
    assert_float_relation(
        Type::Bf16,
        0x1234_0000,
        0x5678_8000,
        Relation::Equal,
    )?;
    assert_float_relation(Type::Bf16, 0x0001, 0x0000, Relation::Greater)?;
    assert_float_relation(Type::Bf16, 0xff80, 0x7f80, Relation::Less)?;
    assert_float_relation(Type::Bf16, 0x7fc0, 0x3f80, Relation::Unordered)?;
    assert_float_relation(Type::Bf16, 0x7f81, 0x0000, Relation::Unordered)?;

    Ok(())
}

#[test]
fn fp8_and_narrow_float_cmp_handles_nan_zeros_subnormals_and_dirty_bits()
-> TestResult {
    // F8e8m0fnu: unsigned scale 2^-127..2^127, 0xff = NaN, dirty high bits.
    assert_float_relation(
        Type::F8e8m0fnu,
        0xdead_007f,
        0xbeef_007f,
        Relation::Equal,
    )?;
    assert_float_relation(Type::F8e8m0fnu, 0x00, 0x01, Relation::Less)?;
    assert_float_relation(Type::F8e8m0fnu, 0xfe, 0x80, Relation::Greater)?;
    assert_float_relation(Type::F8e8m0fnu, 0xff, 0x7f, Relation::Unordered)?;
    assert_float_relation(Type::F8e8m0fnu, 0x7f, 0xff, Relation::Unordered)?;

    // F8e5m2: +0.0 == -0.0, subnormal, +-Inf, NaN, dirty high bits.
    assert_float_relation(
        Type::F8e5m2,
        0xaaaa_0000,
        0xbbbb_0080,
        Relation::Equal,
    )?;
    assert_float_relation(Type::F8e5m2, 0x01, 0x00, Relation::Greater)?;
    assert_float_relation(Type::F8e5m2, 0xfc, 0x7c, Relation::Less)?;
    assert_float_relation(Type::F8e5m2, 0x7d, 0x3c, Relation::Unordered)?;

    // F8e4m3fn: +0.0 == -0.0, 0x7e max, BOTH 0x7f and 0xff are NaN.
    assert_float_relation(
        Type::F8e4m3fn,
        0xdead_0000,
        0xbeef_0080,
        Relation::Equal,
    )?;
    assert_float_relation(Type::F8e4m3fn, 0xfe, 0x7e, Relation::Less)?;
    assert_float_relation(Type::F8e4m3fn, 0x01, 0x00, Relation::Greater)?;
    assert_float_relation(Type::F8e4m3fn, 0x7f, 0x38, Relation::Unordered)?;
    assert_float_relation(Type::F8e4m3fn, 0xff, 0x38, Relation::Unordered)?;

    // F8e4m3fnuz: 0x00 is 0.0, 0x80 is NaN (NOT -0.0!).
    assert_float_relation(
        Type::F8e4m3fnuz,
        0xdead_0000,
        0xbeef_0000,
        Relation::Equal,
    )?;
    assert_float_relation(Type::F8e4m3fnuz, 0x80, 0x00, Relation::Unordered)?;
    assert_float_relation(Type::F8e4m3fnuz, 0x81, 0x00, Relation::Less)?;
    assert_float_relation(Type::F8e4m3fnuz, 0x7f, 0xff, Relation::Greater)?;

    // F8e5m2fnuz: 0x00 is 0.0, 0x80 is NaN (NOT -0.0!).
    assert_float_relation(
        Type::F8e5m2fnuz,
        0xdead_0000,
        0xbeef_0000,
        Relation::Equal,
    )?;
    assert_float_relation(Type::F8e5m2fnuz, 0x80, 0x00, Relation::Unordered)?;
    assert_float_relation(Type::F8e5m2fnuz, 0x81, 0x00, Relation::Less)?;
    assert_float_relation(Type::F8e5m2fnuz, 0x7f, 0xff, Relation::Greater)?;

    // F6e3m2fn, F6e2m3fn, F4e2m1fn: no NaN, +0.0 == -0.0, dirty high bits.
    assert_float_relation(
        Type::F6e3m2fn,
        0xdead_0000,
        0xbeef_0020,
        Relation::Equal,
    )?;
    assert_float_relation(Type::F6e3m2fn, 0x3f, 0x1f, Relation::Less)?;
    assert_float_relation(
        Type::F6e2m3fn,
        0xdead_0000,
        0xbeef_0020,
        Relation::Equal,
    )?;
    assert_float_relation(Type::F6e2m3fn, 0x01, 0x00, Relation::Greater)?;
    assert_float_relation(
        Type::F4e2m1fn,
        0xdead_0000,
        0xbeef_0008,
        Relation::Equal,
    )?;
    assert_float_relation(Type::F4e2m1fn, 0x07, 0x0f, Relation::Greater)?;

    Ok(())
}
