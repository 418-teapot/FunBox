use std::cmp::Ordering;

use isa::test_utils::{add, add_imm};
use isa::{Instruction, RoundingMode, Type};

use super::TestResult;
use crate::execute::ExecuteError;
use crate::execute::execute;
use crate::execute::float::add as float_add;
use crate::memory::Memory;
use crate::regs::Regs;

/// The instruction a form builds, or the error it reports.
type Built = Result<Instruction, Box<dyn std::error::Error>>;

/// A builder of one form of the rejected instruction, from its type and
/// rounding.
type Form = fn(Type, RoundingMode) -> Built;

const FLOATS: [Type; 12] = [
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
];

fn rejected_register_add(kind: Type, rounding: RoundingMode) -> Built {
    add(kind, rounding, false, 3, 1, 2)
}

/// Rejected immediate `add` with `rd == rs1`, so a premature write would show.
fn rejected_immediate_add(kind: Type, rounding: RoundingMode) -> Built {
    add_imm(kind, rounding, false, 1, 1, 1)
}

#[test]
fn a_float_without_a_rounding_mode_leaves_the_registers_unchanged() -> TestResult
{
    let forms: [(&str, Form); 2] = [
        ("add (rr)", rejected_register_add),
        ("add (ri)", rejected_immediate_add),
    ];

    for (form, build) in forms {
        for kind in FLOATS {
            let mut regs = Regs::RESET;
            let mut reference = Regs::RESET;

            regs.write_gpr(1, 5);
            regs.write_gpr(2, 7);
            reference.write_gpr(1, 5);
            reference.write_gpr(2, 7);

            let instruction = build(kind, RoundingMode::None)?;
            let result = execute(&instruction, &mut regs, &mut Memory::new());

            assert_eq!(
                result,
                Err(ExecuteError::InvalidRounding(kind)),
                "{form} {kind:?} without a rounding mode was accepted"
            );
            assert_eq!(
                regs, reference,
                "{form} {kind:?} without a rounding mode changed a register"
            );
        }
    }

    Ok(())
}

fn rounded_add(
    kind: Type,
    rounding: RoundingMode,
    sat: bool,
    lhs: u64,
    rhs: u64,
) -> Result<u64, Box<dyn std::error::Error>> {
    let mut regs = Regs::RESET;

    regs.write_gpr(1, lhs);
    regs.write_gpr(2, rhs);

    let instruction = add(kind, rounding, sat, 3, 1, 2)?;
    let result = execute(&instruction, &mut regs, &mut Memory::new());

    assert!(
        result.is_ok(),
        "{kind:?} {lhs:#x} + {rhs:#x} ({rounding:?}, sat {sat}) failed"
    );

    Ok(regs.read_gpr(3))
}

fn rounded_add_imm(
    kind: Type,
    rounding: RoundingMode,
    sat: bool,
    lhs: u64,
    imm: u32,
) -> Result<u64, Box<dyn std::error::Error>> {
    let mut regs = Regs::RESET;

    regs.write_gpr(1, lhs);

    let instruction = add_imm(kind, rounding, sat, 3, 1, imm)?;
    let result = execute(&instruction, &mut regs, &mut Memory::new());

    assert!(
        result.is_ok(),
        "{kind:?} {lhs:#x} + {imm:#x} ({rounding:?}, sat {sat}) failed"
    );

    Ok(regs.read_gpr(3))
}

#[test]
fn every_float_adds_one_and_one_to_two_through_execute() -> TestResult {
    // The immediate form of `add` carries junk above the format width.
    let cases = [
        (Type::F32, 0x3f80_0000_u64, 0x4000_0000_u64, 0x3f80_0000_u32),
        (Type::Tf32, 0x3f80_0000, 0x4000_0000, 0x3f80_0000),
        (Type::F16, 0x3c00, 0x4000, 0xdead_3c00),
        (Type::Bf16, 0x3f80, 0x4000, 0xdead_3f80),
        (Type::F8e5m2, 0x3c, 0x40, 0xdead_be3c),
        (Type::F8e4m3fn, 0x38, 0x40, 0xdead_be38),
        (Type::F8e5m2fnuz, 0x40, 0x44, 0xdead_be40),
        (Type::F8e4m3fnuz, 0x40, 0x48, 0xdead_be40),
        (Type::F8e8m0fnu, 0x7f, 0x80, 0xdead_be7f),
        (Type::F6e3m2fn, 0x0c, 0x10, 0xdead_becc),
        (Type::F6e2m3fn, 0x08, 0x10, 0xdead_bec8),
        (Type::F4e2m1fn, 0x2, 0x4, 0xdead_be02),
    ];

    for (kind, one, two, imm) in cases {
        assert_eq!(
            rounded_add(kind, RoundingMode::Rne, false, one, one)?,
            two,
            "{kind:?} add 1.0 + 1.0 gave the wrong result"
        );
        assert_eq!(
            rounded_add_imm(kind, RoundingMode::Rne, false, one, imm)?,
            two,
            "{kind:?} add (ri) 1.0 + 1.0 gave the wrong result"
        );
    }

    Ok(())
}

#[test]
fn rounding_and_saturation_reach_the_float_kernels() -> TestResult {
    // 1.0 + 2^-24 ties between 1.0 and 1.0 + 2^-23.
    let (one, tie) = (0x3f80_0000_u64, 0x3380_0000_u64);
    let cases = [
        (RoundingMode::Rup, 0x3f80_0001_u64),
        (RoundingMode::Rne, 0x3f80_0000),
    ];

    for (rounding, expected) in cases {
        assert_eq!(
            rounded_add(Type::F32, rounding, false, one, tie)?,
            expected,
            "f32 1.0 + 2^-24 with {rounding:?}"
        );
    }

    // 448 + 448 overflows to the canonical NaN 0x7f, or to the largest value
    // under `sat`.
    for (sat, expected) in [(false, 0x7f_u64), (true, 0x7e)] {
        assert_eq!(
            rounded_add(Type::F8e4m3fn, RoundingMode::Rne, sat, 0x7e, 0x7e)?,
            expected,
            "f8e4m3fn 448 + 448 (sat {sat})"
        );
    }

    Ok(())
}

/// Rounding modes in the order the tables list their expected bits.
const ROUNDINGS: [RoundingMode; 5] = [
    RoundingMode::Rne,
    RoundingMode::Rtz,
    RoundingMode::Rdn,
    RoundingMode::Rup,
    RoundingMode::Rmm,
];

/// Asserts the exact result bits of `lhs + rhs`.
#[track_caller]
fn check(
    kind: Type,
    rounding: RoundingMode,
    lhs: u64,
    rhs: u64,
    sat: bool,
    expected: u64,
) {
    assert_eq!(
        float_add(kind, rounding, lhs, rhs, sat),
        Ok(expected),
        "{kind:?} {lhs:#x} + {rhs:#x} ({rounding:?}, sat {sat})"
    );
}

#[test]
fn rounding_modes_break_ties_differently() {
    // Each row ties; entries are [rne, rtz, rdn, rup, rmm].
    let cases = [
        (
            Type::F32,
            0x3f80_0000_u64,
            0x3380_0000_u64,
            [
                0x3f80_0000_u64,
                0x3f80_0000,
                0x3f80_0000,
                0x3f80_0001,
                0x3f80_0001,
            ],
        ),
        (
            Type::F32,
            0xbf80_0000,
            0xb380_0000,
            [
                0xbf80_0000,
                0xbf80_0000,
                0xbf80_0001,
                0xbf80_0000,
                0xbf80_0001,
            ],
        ),
        (
            Type::Tf32,
            0x3f80_0000,
            0x3a00_0000,
            [
                0x3f80_0000,
                0x3f80_0000,
                0x3f80_0000,
                0x3f80_2000,
                0x3f80_2000,
            ],
        ),
        (Type::F8e4m3fn, 0x38, 0x18, [0x38, 0x38, 0x38, 0x39, 0x39]),
    ];

    for (kind, lhs, rhs, expected) in cases {
        for (rounding, want) in ROUNDINGS.into_iter().zip(expected) {
            check(kind, rounding, lhs, rhs, false, want);
        }
    }
}

#[test]
fn operands_ignore_high_bits_and_results_are_zero_extended() {
    // Junk above the format width or in the ignored TF32 bits must not show.
    let cases = [
        (
            Type::F32,
            0xffff_ffff_3f80_0000_u64,
            0x3f80_0000_u64,
            0x4000_0000_u64,
        ),
        (Type::F16, 0xdead_beef_0000_3c00, 0x3c00, 0x4000),
        (Type::Bf16, 0xffff_ffff_0000_3f80, 0x3f80, 0x4000),
        (Type::F8e5m2, 0xffff_ffff_ffff_ff3c, 0x3c, 0x40),
        (Type::Tf32, 0xffff_ffff_3fc0_1fff, 0x3f80_0000, 0x4020_0000),
        (Type::F8e4m3fn, 0xffff_ffff_ffff_ff38, 0x38, 0x40),
        (Type::F8e5m2fnuz, 0xffff_ffff_ffff_ff40, 0x40, 0x44),
        (Type::F8e4m3fnuz, 0xffff_ffff_ffff_ff40, 0x40, 0x48),
        (Type::F8e8m0fnu, 0xffff_ffff_ffff_ff7f, 0x7f, 0x80),
        (Type::F6e3m2fn, 0xffff_ffff_ffff_ff4c, 0x0c, 0x10),
        (Type::F6e2m3fn, 0xffff_ffff_ffff_ffc8, 0x08, 0x10),
        (Type::F4e2m1fn, 0xffff_ffff_ffff_ffe2, 0x2, 0x4),
    ];

    for (kind, lhs, rhs, expected) in cases {
        check(kind, RoundingMode::Rne, lhs, rhs, false, expected);
    }
}

#[test]
fn subnormals_are_preserved() {
    check(
        Type::F32,
        RoundingMode::Rne,
        0x0000_0001,
        0x0000_0001,
        false,
        0x0000_0002,
    );
    check(Type::F16, RoundingMode::Rne, 0x0001, 0x0001, false, 0x0002);
    check(Type::Bf16, RoundingMode::Rne, 0x0001, 0x0001, false, 0x0002);
    check(Type::F8e5m2, RoundingMode::Rne, 0x01, 0x01, false, 0x02);
    check(
        Type::Tf32,
        RoundingMode::Rne,
        0x0000_2000,
        0x0000_2000,
        false,
        0x0000_4000,
    );
    check(Type::F8e4m3fn, RoundingMode::Rne, 0x01, 0x01, false, 0x02);
    // 2^-7 + (-2^-9) stays denormal, at 3 * 2^-9.
    check(Type::F8e4m3fn, RoundingMode::Rne, 0x04, 0x81, false, 0x03);
}

#[test]
fn nan_results_carry_the_canonical_pattern() {
    // Every NaN result is the positive canonical pattern.
    let cases = [
        (Type::F32, 0x7f80_0000_u64, 0xff80_0000_u64, 0x7fc0_0000_u64),
        (Type::F32, 0x7fc1_2345, 0x3f80_0000, 0x7fc0_0000),
        (Type::Tf32, 0x7f80_0000, 0xff80_0000, 0x7fc0_0000),
        (Type::F16, 0x7c00, 0xfc00, 0x7e00),
        (Type::Bf16, 0x7f80, 0xff80, 0x7fc0),
        (Type::F8e5m2, 0x7c, 0xfc, 0x7e),
        // E4M3FN canonicalizes both NaN encodings, 0x7f and 0xff, to 0x7f.
        (Type::F8e4m3fn, 0x7f, 0x38, 0x7f),
        (Type::F8e4m3fn, 0xff, 0x38, 0x7f),
    ];

    for (kind, lhs, rhs, nan) in cases {
        check(kind, RoundingMode::Rne, lhs, rhs, false, nan);
        check(kind, RoundingMode::Rne, lhs, rhs, true, nan);
    }
}

#[test]
fn satfinite_saturates_finite_overflow_only() {
    // With `sat` a finite overflow is the largest value; without it the sum
    // stays unsaturated, as an infinity or as a NaN.
    let cases = [
        (Type::F32, 0x7f7f_ffff_u64, 0x7f80_0000_u64, 0x7f7f_ffff_u64),
        (Type::Tf32, 0x7f7f_e000, 0x7f80_0000, 0x7f7f_e000),
        (Type::F16, 0x7bff, 0x7c00, 0x7bff),
        (Type::Bf16, 0x7f7f, 0x7f80, 0x7f7f),
        (Type::F8e5m2, 0x7b, 0x7c, 0x7b),
        // E4M3FN reports the overflow as the canonical NaN 0x7f, or as the
        // largest value.
        (Type::F8e4m3fn, 0x7e, 0x7f, 0x7e),
    ];

    for (kind, largest, unsaturated, saturated) in cases {
        check(
            kind,
            RoundingMode::Rne,
            largest,
            largest,
            false,
            unsaturated,
        );
        check(kind, RoundingMode::Rne, largest, largest, true, saturated);
    }

    check(Type::F8e4m3fn, RoundingMode::Rne, 0x7e, 0x60, false, 0x7f);
    check(Type::F8e4m3fn, RoundingMode::Rne, 0x7e, 0x60, true, 0x7e);

    // The saturation keeps the sign of the sum, the NaN does not.
    check(Type::F8e4m3fn, RoundingMode::Rne, 0xfe, 0xfe, false, 0x7f);
    check(Type::F8e4m3fn, RoundingMode::Rne, 0xfe, 0xfe, true, 0xfe);
}

#[test]
fn unsupported_types_are_rejected() {
    let cases = [
        (Type::U64, RoundingMode::Rne),
        (Type::S8, RoundingMode::None),
        (Type::Bool, RoundingMode::Rne),
    ];

    for (kind, rounding) in cases {
        assert_eq!(
            float_add(kind, rounding, 0, 0, false),
            Err(ExecuteError::UnsupportedType(kind)),
            "{kind:?} with {rounding:?}"
        );
    }
}

#[test]
fn satfinite_keeps_a_genuine_infinity() {
    // Inf + 1.0 is exactly Inf, not an overflow, so `sat` leaves it alone.
    let cases = [
        (Type::F32, 0x7f80_0000_u64, 0x3f80_0000_u64),
        (Type::Tf32, 0x7f80_0000, 0x3f80_0000),
        (Type::F16, 0x7c00, 0x3c00),
        (Type::Bf16, 0x7f80, 0x3f80),
        (Type::F8e5m2, 0xfc, 0xbc),
    ];

    for (kind, infinity, one) in cases {
        check(kind, RoundingMode::Rne, infinity, one, true, infinity);
    }
}

#[test]
fn exact_zero_sums_take_their_sign_from_the_operands_and_the_rounding() {
    // 1.0 + (-1.0) is +0, except that rounding down makes it -0.
    let cases = [(Type::F8e4m3fn, 0x38_u64, 0xb8_u64, 0x80_u64)];

    for (kind, one, negative_one, negative_zero) in cases {
        for rounding in ROUNDINGS {
            let zero = if rounding == RoundingMode::Rdn {
                negative_zero
            } else {
                0
            };

            check(kind, rounding, one, negative_one, false, zero);
        }
    }

    // A zero sum takes the sign of its zero operands, or of the rounding.
    for sat in [false, true] {
        check(Type::F8e4m3fn, RoundingMode::Rne, 0x80, 0x80, sat, 0x80);
        check(Type::F8e4m3fn, RoundingMode::Rne, 0x00, 0x00, sat, 0x00);
        check(Type::F8e4m3fn, RoundingMode::Rne, 0x00, 0x80, sat, 0x00);
        check(Type::F8e4m3fn, RoundingMode::Rdn, 0x00, 0x80, sat, 0x80);
        check(Type::F4e2m1fn, RoundingMode::Rne, 0x08, 0x08, sat, 0x08);
        check(Type::F4e2m1fn, RoundingMode::Rdn, 0x00, 0x08, sat, 0x08);
    }
}

#[test]
fn e4m3_rounds_up_to_its_nan_pattern_only_without_sat() {
    // 448 + 32 is 480, which rounds to the canonical NaN 0x7f; truncation
    // keeps it out of reach.
    check(Type::F8e4m3fn, RoundingMode::Rtz, 0x7e, 0x60, false, 0x7e);
    check(Type::F8e4m3fn, RoundingMode::Rtz, 0x7e, 0x60, true, 0x7e);
    check(Type::F8e4m3fn, RoundingMode::Rne, 0x7e, 0x01, false, 0x7e);
    check(Type::F8e4m3fn, RoundingMode::Rne, 0x7e, 0x01, true, 0x7e);
}

#[test]
fn e4m3fnuz_rounds_midpoints() {
    // 1 + 2^-4 ties between 1.0 and 1.125.
    let cases = [
        (0x20_u64, [0x40_u64, 0x40, 0x40, 0x41, 0x41]),
        (0x28, [0x41, 0x41, 0x41, 0x41, 0x41]),
    ];

    for (addend, expected) in cases {
        for (rounding, want) in ROUNDINGS.into_iter().zip(expected) {
            check(Type::F8e4m3fnuz, rounding, 0x40, addend, false, want);
        }
    }

    // The same tie below zero.
    for (rounding, want) in ROUNDINGS
        .into_iter()
        .zip([0xc0_u64, 0xc0, 0xc1, 0xc0, 0xc1])
    {
        check(Type::F8e4m3fnuz, rounding, 0xc0, 0xa0, false, want);
    }
}

#[test]
fn e5m2fnuz_rounds_midpoints() {
    // 1 + 2^-3 ties between 1.0 and 1.25.
    let cases = [
        (0x34_u64, [0x40_u64, 0x40, 0x40, 0x41, 0x41]),
        (0x38, [0x41, 0x41, 0x41, 0x41, 0x41]),
    ];

    for (addend, expected) in cases {
        for (rounding, want) in ROUNDINGS.into_iter().zip(expected) {
            check(Type::F8e5m2fnuz, rounding, 0x40, addend, false, want);
        }
    }

    // The same tie below zero.
    for (rounding, want) in ROUNDINGS
        .into_iter()
        .zip([0xc0_u64, 0xc0, 0xc1, 0xc0, 0xc1])
    {
        check(Type::F8e5m2fnuz, rounding, 0xc0, 0xb4, false, want);
    }
}

#[test]
fn e8m0fnu_rounds_midpoints() {
    // Midpoints of neighbouring powers of two; a one-bit significand ties up.
    let ties = [
        (0x7f_u64, 0x7e_u64, [0x80_u64, 0x7f, 0x7f, 0x80, 0x80]),
        (0x80, 0x7f, [0x81, 0x80, 0x80, 0x81, 0x81]),
    ];

    for (lhs, rhs, expected) in ties {
        for (rounding, want) in ROUNDINGS.into_iter().zip(expected) {
            check(Type::F8e8m0fnu, rounding, lhs, rhs, false, want);
        }
    }
}

/// An exact integer model of a finite-only format, independent of the crate.
struct FixedFormat {
    kind: Type,
    exp_bits: u32,
    frac_bits: u32,
}

impl FixedFormat {
    fn width(&self) -> u32 {
        1 + self.exp_bits + self.frac_bits
    }

    fn decode(&self, bits: u64) -> (bool, u64) {
        let negative = bits >> (self.width() - 1) == 1;
        let exponent =
            (bits >> self.frac_bits) & ((1_u64 << self.exp_bits) - 1);
        let fraction = bits & ((1_u64 << self.frac_bits) - 1);

        if exponent == 0 {
            (negative, fraction)
        } else {
            let significand = (1_u64 << self.frac_bits) + fraction;

            (negative, significand << (exponent - 1))
        }
    }

    /// The count of the largest finite value of the format.
    fn largest(&self) -> u64 {
        self.decode((1_u64 << (self.width() - 1)) - 1).1
    }

    fn positive_bits(&self, magnitude: u64) -> u64 {
        let found: Vec<u64> = (0..(1_u64 << (self.width() - 1)))
            .filter(|bits| self.decode(*bits) == (false, magnitude))
            .collect();

        assert_eq!(found.len(), 1, "{magnitude} is not a value of the format");

        found[0]
    }

    /// Rounds a count to the format; a finite-only format has one answer for a
    /// sum out of range, whatever `sat` says.
    fn round(
        &self,
        magnitude: u64,
        negative: bool,
        rounding: RoundingMode,
    ) -> u64 {
        let sign = u64::from(negative) << (self.width() - 1);

        if magnitude == 0 {
            return sign;
        }

        let leading = magnitude.bit_width();
        let unit = 1_u64 << leading.saturating_sub(1 + self.frac_bits);
        let (steps, lost) = (magnitude / unit, magnitude % unit);

        let away_from_zero = lost > 0
            && match rounding {
                RoundingMode::Rdn => negative,
                RoundingMode::Rup => !negative,
                RoundingMode::Rne => {
                    lost * 2 > unit || (lost * 2 == unit && steps % 2 == 1)
                }
                RoundingMode::Rmm => lost * 2 >= unit,
                // The kernel reports a missing rounding mode before it adds.
                RoundingMode::None | RoundingMode::Rtz => false,
            };
        let rounded =
            ((steps + u64::from(away_from_zero)) * unit).min(self.largest());

        sign | self.positive_bits(rounded)
    }

    fn add(&self, rounding: RoundingMode, lhs: u64, rhs: u64) -> u64 {
        let (lhs_negative, lhs) = self.decode(lhs);
        let (rhs_negative, rhs) = self.decode(rhs);

        let (negative, magnitude) = match (lhs_negative, rhs_negative) {
            (true, true) => (true, lhs + rhs),
            (false, false) => (false, lhs + rhs),
            (true, false) | (false, true) => match lhs.cmp(&rhs) {
                Ordering::Greater => (lhs_negative, lhs - rhs),
                Ordering::Less => (rhs_negative, rhs - lhs),
                Ordering::Equal => (rounding == RoundingMode::Rdn, 0),
            },
        };

        self.round(magnitude, negative, rounding)
    }
}

const FINITE_ONLY: [FixedFormat; 3] = [
    FixedFormat {
        kind: Type::F6e3m2fn,
        exp_bits: 3,
        frac_bits: 2,
    },
    FixedFormat {
        kind: Type::F6e2m3fn,
        exp_bits: 2,
        frac_bits: 3,
    },
    FixedFormat {
        kind: Type::F4e2m1fn,
        exp_bits: 2,
        frac_bits: 1,
    },
];

#[test]
fn every_sum_of_the_narrow_formats_matches_an_exact_reference() {
    for format in FINITE_ONLY {
        for lhs in 0..(1_u32 << format.width()) {
            for rhs in 0..(1_u32 << format.width()) {
                for rounding in ROUNDINGS {
                    let expected =
                        format.add(rounding, u64::from(lhs), u64::from(rhs));

                    for sat in [false, true] {
                        assert_eq!(
                            float_add(
                                format.kind,
                                rounding,
                                u64::from(lhs),
                                u64::from(rhs),
                                sat
                            ),
                            Ok(expected),
                            "{:?} {lhs:#x} + {rhs:#x} ({rounding:?}, sat {sat})",
                            format.kind,
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn immediate_add_of_the_narrow_formats_matches_the_exact_reference()
-> TestResult {
    for format in FINITE_ONLY {
        let junk = 0xdead_be00_u32;

        for lhs in 0..(1_u32 << format.width()) {
            for rhs in 0..(1_u32 << format.width()) {
                let expected = format.add(
                    RoundingMode::Rne,
                    u64::from(lhs),
                    u64::from(rhs),
                );

                assert_eq!(
                    rounded_add_imm(
                        format.kind,
                        RoundingMode::Rne,
                        false,
                        u64::from(lhs),
                        junk | rhs
                    )?,
                    expected,
                    "{:?} {lhs:#x} + {rhs:#x} through immediate add",
                    format.kind,
                );
            }
        }
    }

    Ok(())
}

/// An exact integer model of an FNUZ format, independent of the crate.
struct FnuzFormat {
    kind: Type,
    exp_bits: u32,
    frac_bits: u32,
}

impl FnuzFormat {
    const fn width(&self) -> u32 {
        1 + self.exp_bits + self.frac_bits
    }

    const fn nan(&self) -> u64 {
        1 << (self.width() - 1)
    }

    const fn zero() -> u64 {
        0
    }

    fn decode(&self, bits: u64) -> Option<(bool, u64)> {
        if bits == self.nan() {
            return None;
        }

        let negative = bits >> (self.width() - 1) == 1;
        let exponent =
            (bits >> self.frac_bits) & ((1_u64 << self.exp_bits) - 1);
        let fraction = bits & ((1_u64 << self.frac_bits) - 1);

        Some((
            negative,
            if exponent == 0 {
                fraction
            } else {
                ((1_u64 << self.frac_bits) + fraction) << (exponent - 1)
            },
        ))
    }

    /// The count of the largest finite value of the format.
    fn largest(&self) -> u64 {
        match self.decode((1_u64 << (self.width() - 1)) - 1) {
            Some((_, magnitude)) => magnitude,
            None => unreachable!("the largest encoding is not the NaN"),
        }
    }

    fn encode(&self, negative: bool, magnitude: u64) -> u64 {
        let sign = u64::from(negative) << (self.width() - 1);

        if magnitude == 0 {
            return sign | Self::zero();
        }

        let field = if magnitude < (1_u64 << self.frac_bits) {
            0
        } else {
            let leading = magnitude.bit_width();

            u64::from(leading) - u64::from(self.frac_bits)
        };
        let fraction = if field == 0 {
            magnitude
        } else {
            (magnitude >> (field - 1)) - (1_u64 << self.frac_bits)
        };

        sign | (field << self.frac_bits) | fraction
    }

    fn add(
        &self,
        rounding: RoundingMode,
        lhs: u64,
        rhs: u64,
        sat: bool,
    ) -> u64 {
        let (Some((lhs_negative, lhs)), Some((rhs_negative, rhs))) =
            (self.decode(lhs), self.decode(rhs))
        else {
            return self.nan();
        };

        let (negative, magnitude) = match (lhs_negative, rhs_negative) {
            (true, true) => (true, lhs + rhs),
            (false, false) => (false, lhs + rhs),
            // Equal counts are the one zero; the larger count keeps its sign.
            (true, false) | (false, true) => match lhs.cmp(&rhs) {
                Ordering::Greater => (lhs_negative, lhs - rhs),
                Ordering::Less => (rhs_negative, rhs - lhs),
                Ordering::Equal => (rounding == RoundingMode::Rdn, 0),
            },
        };

        if magnitude == 0 {
            return Self::zero();
        }

        let largest = self.largest();

        let leading = magnitude.bit_width();
        let unit = 1_u64 << leading.saturating_sub(1 + self.frac_bits);
        let (steps, lost) = (magnitude / unit, magnitude % unit);

        let away_from_zero = lost > 0
            && match rounding {
                RoundingMode::Rdn => negative,
                RoundingMode::Rup => !negative,
                RoundingMode::Rne => {
                    lost * 2 > unit || (lost * 2 == unit && steps % 2 == 1)
                }
                RoundingMode::Rmm => lost * 2 >= unit,
                // The kernel reports a missing rounding mode before it adds.
                RoundingMode::None | RoundingMode::Rtz => false,
            };
        let rounded = (steps + u64::from(away_from_zero)) * unit;

        if rounded > largest {
            // No infinity: the NaN unless `sat` or truncation keeps the boundary
            // value.
            let toward_zero = matches!(
                (rounding, negative),
                (RoundingMode::Rtz, _)
                    | (RoundingMode::Rdn, false)
                    | (RoundingMode::Rup, true)
            );

            return if sat || toward_zero {
                self.encode(negative, largest)
            } else {
                self.nan()
            };
        }

        self.encode(negative, rounded)
    }
}

const FNUZ: [FnuzFormat; 2] = [
    FnuzFormat {
        kind: Type::F8e4m3fnuz,
        exp_bits: 4,
        frac_bits: 3,
    },
    FnuzFormat {
        kind: Type::F8e5m2fnuz,
        exp_bits: 5,
        frac_bits: 2,
    },
];

#[test]
fn every_sum_of_the_fnuz_formats_matches_an_exact_reference() {
    for format in FNUZ {
        for lhs in 0..(1_u32 << format.width()) {
            for rhs in 0..(1_u32 << format.width()) {
                for rounding in ROUNDINGS {
                    for sat in [false, true] {
                        let (lhs, rhs) = (u64::from(lhs), u64::from(rhs));

                        assert_eq!(
                            float_add(format.kind, rounding, lhs, rhs, sat),
                            Ok(format.add(rounding, lhs, rhs, sat)),
                            "{:?} {lhs:#x} + {rhs:#x} ({rounding:?}, sat {sat})",
                            format.kind,
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn immediate_add_of_the_fnuz_formats_matches_the_exact_reference() -> TestResult
{
    for format in FNUZ {
        let junk = 0xdead_be00_u32;

        for lhs in 0..(1_u32 << format.width()) {
            for rhs in 0..(1_u32 << format.width()) {
                let (lhs, rhs) = (u64::from(lhs), u64::from(rhs));

                assert_eq!(
                    rounded_add_imm(
                        format.kind,
                        RoundingMode::Rne,
                        false,
                        lhs,
                        junk | u32::try_from(rhs).unwrap_or(0)
                    )?,
                    format.add(RoundingMode::Rne, lhs, rhs, false),
                    "{:?} {lhs:#x} + {rhs:#x} through immediate add",
                    format.kind,
                );
            }
        }
    }

    Ok(())
}

/// An exact integer model of E8M0, independent of the crate.
struct E8m0;

impl E8m0 {
    const NAN: u64 = 0xff;
    const LARGEST: u64 = 0xfe;

    fn add(rounding: RoundingMode, lhs: u64, rhs: u64, sat: bool) -> u64 {
        if lhs == Self::NAN || rhs == Self::NAN {
            return Self::NAN;
        }

        // `2^a + 2^b` ties between `2^top` and `2^(top + 1)` only at a gap of 1.
        let (top, gap) = (lhs.max(rhs), lhs.abs_diff(rhs));
        let rounded = if gap == 0 {
            top + 1
        } else {
            match rounding {
                RoundingMode::Rne | RoundingMode::Rmm => {
                    top + u64::from(gap == 1)
                }
                RoundingMode::Rup => top + 1,
                RoundingMode::Rtz | RoundingMode::Rdn | RoundingMode::None => {
                    top
                }
            }
        };

        if rounded > Self::LARGEST {
            // No infinity: the NaN unless `sat` or truncation keeps the boundary
            // value.
            let toward_zero =
                matches!(rounding, RoundingMode::Rtz | RoundingMode::Rdn);

            return if sat || toward_zero {
                Self::LARGEST
            } else {
                Self::NAN
            };
        }

        rounded
    }
}

#[test]
fn every_sum_of_e8m0_matches_an_exact_reference() {
    const WIDTH: u32 = 8;

    for lhs in 0..(1_u32 << WIDTH) {
        for rhs in 0..(1_u32 << WIDTH) {
            for rounding in ROUNDINGS {
                for sat in [false, true] {
                    let (lhs, rhs) = (u64::from(lhs), u64::from(rhs));

                    assert_eq!(
                        float_add(Type::F8e8m0fnu, rounding, lhs, rhs, sat),
                        Ok(E8m0::add(rounding, lhs, rhs, sat)),
                        "f8e8m0fnu {lhs:#x} + {rhs:#x} ({rounding:?}, sat {sat})",
                    );
                }
            }
        }
    }
}

#[test]
fn immediate_add_of_e8m0_matches_the_exact_reference() -> TestResult {
    let junk = 0xdead_be00_u32;

    for lhs in 0..(1_u32 << 8) {
        for rhs in 0..(1_u32 << 8) {
            let (lhs, rhs) = (u64::from(lhs), u64::from(rhs));

            assert_eq!(
                rounded_add_imm(
                    Type::F8e8m0fnu,
                    RoundingMode::Rne,
                    false,
                    lhs,
                    junk | u32::try_from(rhs).unwrap_or(0)
                )?,
                E8m0::add(RoundingMode::Rne, lhs, rhs, false),
                "f8e8m0fnu {lhs:#x} + {rhs:#x} through immediate add",
            );
        }
    }

    Ok(())
}

/// An exact integer model of E4M3FN, independent of the crate.
struct E4m3fn;

impl E4m3fn {
    const CANONICAL_NAN: u64 = 0x7f;

    fn decode(bits: u64) -> Option<(bool, u64)> {
        if bits & 0x7f == Self::CANONICAL_NAN {
            return None;
        }

        let negative = bits >> 7 == 1;
        let exponent = (bits >> 3) & 0xf;
        let fraction = bits & 0x7;

        Some((
            negative,
            if exponent == 0 {
                fraction
            } else {
                (8 + fraction) << (exponent - 1)
            },
        ))
    }

    fn largest() -> u64 {
        match Self::decode(0x7e) {
            Some((_, magnitude)) => magnitude,
            None => unreachable!("0x7e is the largest finite E4M3FN value"),
        }
    }

    fn encode(negative: bool, magnitude: u64) -> u64 {
        let sign = u64::from(negative) << 7;

        if magnitude == 0 {
            return sign;
        }

        let field = if magnitude < 8 {
            0
        } else {
            u64::from(magnitude.bit_width()) - 3
        };
        let fraction = if field == 0 {
            magnitude
        } else {
            (magnitude >> (field - 1)) - 8
        };

        sign | (field << 3) | fraction
    }

    fn add(rounding: RoundingMode, lhs: u64, rhs: u64, sat: bool) -> u64 {
        let (Some((lhs_negative, lhs)), Some((rhs_negative, rhs))) =
            (Self::decode(lhs), Self::decode(rhs))
        else {
            return Self::CANONICAL_NAN;
        };

        let (negative, magnitude) = match (lhs_negative, rhs_negative) {
            (true, true) => (true, lhs + rhs),
            (false, false) => (false, lhs + rhs),
            (true, false) | (false, true) => match lhs.cmp(&rhs) {
                Ordering::Greater => (lhs_negative, lhs - rhs),
                Ordering::Less => (rhs_negative, rhs - lhs),
                Ordering::Equal => (rounding == RoundingMode::Rdn, 0),
            },
        };

        if magnitude == 0 {
            return Self::encode(negative, 0);
        }

        let largest = Self::largest();
        let leading = magnitude.bit_width();
        let unit = 1_u64 << leading.saturating_sub(4);
        let (steps, lost) = (magnitude / unit, magnitude % unit);

        let away_from_zero = lost > 0
            && match rounding {
                RoundingMode::Rdn => negative,
                RoundingMode::Rup => !negative,
                RoundingMode::Rne => {
                    lost * 2 > unit || (lost * 2 == unit && steps % 2 == 1)
                }
                RoundingMode::Rmm => lost * 2 >= unit,
                RoundingMode::None | RoundingMode::Rtz => false,
            };
        let rounded = (steps + u64::from(away_from_zero)) * unit;

        if rounded > largest {
            let toward_zero = matches!(
                (rounding, negative),
                (RoundingMode::Rtz, _)
                    | (RoundingMode::Rdn, false)
                    | (RoundingMode::Rup, true)
            );

            return if sat || toward_zero {
                Self::encode(negative, largest)
            } else {
                Self::CANONICAL_NAN
            };
        }

        Self::encode(negative, rounded)
    }
}

#[test]
fn every_sum_of_e4m3fn_matches_an_exact_reference() {
    for lhs in 0..(1_u32 << 8) {
        for rhs in 0..(1_u32 << 8) {
            for rounding in ROUNDINGS {
                for sat in [false, true] {
                    let (lhs, rhs) = (u64::from(lhs), u64::from(rhs));

                    assert_eq!(
                        float_add(Type::F8e4m3fn, rounding, lhs, rhs, sat),
                        Ok(E4m3fn::add(rounding, lhs, rhs, sat)),
                        "f8e4m3fn {lhs:#x} + {rhs:#x} ({rounding:?}, sat {sat})",
                    );
                }
            }
        }
    }
}

#[test]
fn immediate_add_of_e4m3fn_matches_the_exact_reference() -> TestResult {
    let junk = 0xdead_be00_u32;

    for lhs in 0..(1_u32 << 8) {
        for rhs in 0..(1_u32 << 8) {
            let (lhs, rhs) = (u64::from(lhs), u64::from(rhs));

            assert_eq!(
                rounded_add_imm(
                    Type::F8e4m3fn,
                    RoundingMode::Rne,
                    false,
                    lhs,
                    junk | u32::try_from(rhs).unwrap_or(0)
                )?,
                E4m3fn::add(RoundingMode::Rne, lhs, rhs, false),
                "f8e4m3fn {lhs:#x} + {rhs:#x} through immediate add",
            );
        }
    }

    Ok(())
}
