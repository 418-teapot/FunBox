//! Public execution tests of the floating-point types, and the kernel tests
//! behind them.

use crate::execute::ExecuteError;
use crate::execute::execute;
use crate::execute::float::add as float_add;
use crate::isa::{Instruction, RoundingMode, Type};
use crate::regs::Regs;

fn rejected_register_add(kind: Type, rounding: RoundingMode) -> Instruction {
    Instruction::Add {
        kind,
        rounding,
        sat: false,
        rd: 3,
        rs1: 1,
        rs2: 2,
    }
}

/// Rejected `addi` with `rd == rs1`, so a premature write would show.
fn rejected_immediate_add(kind: Type, rounding: RoundingMode) -> Instruction {
    Instruction::Addi {
        kind,
        rounding,
        sat: false,
        rd: 1,
        rs1: 1,
        imm: 1,
    }
}

#[test]
fn a_float_without_a_rounding_mode_leaves_the_registers_unchanged() {
    let kinds = [
        Type::F32,
        Type::Tf32,
        Type::F16,
        Type::Bf16,
        Type::F8e5m2,
        Type::F8e4m3,
    ];
    let forms = [
        (
            "add",
            rejected_register_add as fn(Type, RoundingMode) -> Instruction,
        ),
        ("addi", rejected_immediate_add),
    ];

    for (form, build) in forms {
        for kind in kinds {
            let mut regs = Regs::RESET;
            let mut reference = Regs::RESET;

            regs.write(1, 5);
            regs.write(2, 7);
            reference.write(1, 5);
            reference.write(2, 7);

            let result = execute(build(kind, RoundingMode::None), &mut regs);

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
}

fn rounded_add(
    kind: Type,
    rounding: RoundingMode,
    sat: bool,
    lhs: u64,
    rhs: u64,
) -> u64 {
    let mut regs = Regs::RESET;

    regs.write(1, lhs);
    regs.write(2, rhs);

    let result = execute(
        Instruction::Add {
            kind,
            rounding,
            sat,
            rd: 3,
            rs1: 1,
            rs2: 2,
        },
        &mut regs,
    );

    assert_eq!(
        result,
        Ok(()),
        "{kind:?} {lhs:#x} + {rhs:#x} ({rounding:?}, sat {sat}) failed"
    );

    regs.read(3)
}

fn rounded_addi(
    kind: Type,
    rounding: RoundingMode,
    sat: bool,
    lhs: u64,
    imm: u32,
) -> u64 {
    let mut regs = Regs::RESET;

    regs.write(1, lhs);

    let result = execute(
        Instruction::Addi {
            kind,
            rounding,
            sat,
            rd: 3,
            rs1: 1,
            imm,
        },
        &mut regs,
    );

    assert_eq!(
        result,
        Ok(()),
        "{kind:?} {lhs:#x} + {imm:#x} ({rounding:?}, sat {sat}) failed"
    );

    regs.read(3)
}

#[test]
fn every_float_format_adds_one_and_one_to_two_through_execute() {
    // 1.0 and 2.0 hand-encoded per format, with the low bits of the word
    // as the format lays them out. The `addi` immediate carries junk above
    // the format width where there is room for it, so only the format bits
    // can produce the expected result.
    let cases = [
        (Type::F32, 0x3f80_0000_u64, 0x4000_0000_u64, 0x3f80_0000_u32),
        (Type::Tf32, 0x3f80_0000, 0x4000_0000, 0x3f80_0000),
        (Type::F16, 0x3c00, 0x4000, 0xdead_3c00),
        (Type::Bf16, 0x3f80, 0x4000, 0xdead_3f80),
        (Type::F8e5m2, 0x3c, 0x40, 0xdead_be3c),
        (Type::F8e4m3, 0x38, 0x40, 0xdead_be38),
    ];

    for (kind, one, two, imm) in cases {
        assert_eq!(
            rounded_add(kind, RoundingMode::Rne, false, one, one),
            two,
            "{kind:?} add 1.0 + 1.0 gave the wrong result"
        );
        assert_eq!(
            rounded_addi(kind, RoundingMode::Rne, false, one, imm),
            two,
            "{kind:?} addi 1.0 + 1.0 gave the wrong result"
        );
    }
}

#[test]
fn rounding_and_saturation_reach_the_float_kernels() {
    // 1.0 + 2^-24 is a tie between 1.0 and 1.0 + 2^-23: rounding up
    // takes the larger neighbour, ties-to-even keeps 1.0.
    let (one, tie) = (0x3f80_0000_u64, 0x3380_0000_u64);
    let cases = [
        (RoundingMode::Rup, 0x3f80_0001_u64),
        (RoundingMode::Rne, 0x3f80_0000),
    ];

    for (rounding, expected) in cases {
        assert_eq!(
            rounded_add(Type::F32, rounding, false, one, tie),
            expected,
            "f32 1.0 + 2^-24 with {rounding:?}"
        );
    }

    // 240 + 240 overflows plain E4M3: unsaturated it becomes the infinity
    // 0x78, saturated the largest finite 0x77.
    for (sat, expected) in [(false, 0x78_u64), (true, 0x77)] {
        assert_eq!(
            rounded_add(Type::F8e4m3, RoundingMode::Rne, sat, 0x77, 0x77),
            expected,
            "f8e4m3 240 + 240 (sat {sat})"
        );
    }
}

/// Rounding modes in the order the tables list their expected bits.
const ROUNDINGS: [RoundingMode; 5] = [
    RoundingMode::Rne,
    RoundingMode::Rtz,
    RoundingMode::Rdn,
    RoundingMode::Rup,
    RoundingMode::Rmm,
];

/// Asserts the exact result bits of `lhs + rhs`, as hand-computed from the
/// format definition.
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
fn one_plus_one_is_two_in_every_format() {
    // 1.0 + 1.0 = 2.0, hand-encoded per format: the exponent field is
    // tapped once and the mantissa stays zero.
    let cases = [
        (Type::F32, 0x3f80_0000_u64, 0x4000_0000_u64),
        (Type::Tf32, 0x3f80_0000, 0x4000_0000),
        (Type::F16, 0x3c00, 0x4000),
        (Type::Bf16, 0x3f80, 0x4000),
        (Type::F8e5m2, 0x3c, 0x40),
        (Type::F8e4m3, 0x38, 0x40),
    ];

    for (kind, one, two) in cases {
        check(kind, RoundingMode::Rne, one, one, false, two);
    }
}

#[test]
fn rounding_modes_break_ties_differently() {
    // Each row sums to a value exactly halfway between two neighbours, so
    // each mode shows its rule; entries are [rne, rtz, rdn, rup, rmm].
    let cases = [
        // 1.0 + 2^-24, a tie between 1.0 and 1 + 2^-23.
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
        // -(1.0 + 2^-24), the same tie below zero: rounding down and
        // rounding away from zero now pick the larger magnitude.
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
        // 1.0 + 2^-11, a tie between 1.0 and 1 + 2^-10 in TF32.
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
        // 1.0 + 2^-4, a tie between 0x38 and 0x39 in plain E4M3.
        (Type::F8e4m3, 0x38, 0x18, [0x38, 0x38, 0x38, 0x39, 0x39]),
    ];

    for (kind, lhs, rhs, expected) in cases {
        for (rounding, want) in ROUNDINGS.into_iter().zip(expected) {
            check(kind, rounding, lhs, rhs, false, want);
        }
    }
}

#[test]
fn operands_ignore_high_bits_and_results_are_zero_extended() {
    // 1.0 with junk above the format width, or in the ignored low TF32
    // bits, must behave like a clean 1.0, and the result carries no junk.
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
        (Type::F8e4m3, 0xffff_ffff_ffff_ff38, 0x38, 0x40),
        // 1.5 (0x3fc00000) with junk in the low 13 bits, plus 1.0 = 2.5,
        // whose TF32 word ends in 13 zero bits.
        (Type::Tf32, 0xffff_ffff_3fc0_1fff, 0x3f80_0000, 0x4020_0000),
    ];

    for (kind, lhs, rhs, expected) in cases {
        check(kind, RoundingMode::Rne, lhs, rhs, false, expected);
    }
}

#[test]
fn subnormals_are_preserved() {
    // Plain E4M3 keeps denormals: 2^-9 + 2^-9 = 2^-8, and 2^-7 + (-2^-9)
    // stays denormal at 3 * 2^-9.
    check(Type::F8e4m3, RoundingMode::Rne, 0x01, 0x01, false, 0x02);
    check(Type::F8e4m3, RoundingMode::Rne, 0x04, 0x81, false, 0x03);
    // The smallest denormal of every remaining format, doubled: 0x1
    // carries an exponent field of zero and a single fraction bit.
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
    // The same for TF32, whose smallest denormal is 0x2000 in the f32
    // word layout.
    check(
        Type::Tf32,
        RoundingMode::Rne,
        0x0000_2000,
        0x0000_2000,
        false,
        0x0000_4000,
    );
}

#[test]
fn nan_results_carry_the_canonical_pattern() {
    // Inf + (-Inf) is an invalid operation, and every format answers it
    // with its positive canonical NaN, whatever payload the operands had.
    let cases = [
        (Type::F32, 0x7f80_0000_u64, 0xff80_0000_u64, 0x7fc0_0000_u64),
        (Type::F32, 0x7fc1_2345, 0x3f80_0000, 0x7fc0_0000),
        (Type::Tf32, 0x7f80_0000, 0xff80_0000, 0x7fc0_0000),
        (Type::F16, 0x7c00, 0xfc00, 0x7e00),
        (Type::Bf16, 0x7f80, 0xff80, 0x7fc0),
        (Type::F8e5m2, 0x7c, 0xfc, 0x7e),
        (Type::F8e4m3, 0x78, 0xf8, 0x7c),
        (Type::F8e4m3, 0x7f, 0x38, 0x7c),
    ];

    for (kind, lhs, rhs, nan) in cases {
        check(kind, RoundingMode::Rne, lhs, rhs, false, nan);
        check(kind, RoundingMode::Rne, lhs, rhs, true, nan);
    }
}

#[test]
fn satfinite_saturates_finite_overflow_only() {
    // Adding the largest finite value to itself overflows: without `sat`
    // the result is an infinity, with `sat` the largest finite value of
    // the same sign.
    let cases = [
        (Type::F32, 0x7f7f_ffff_u64, 0x7f80_0000_u64, 0x7f7f_ffff_u64),
        (Type::Tf32, 0x7f7f_e000, 0x7f80_0000, 0x7f7f_e000),
        (Type::F16, 0x7bff, 0x7c00, 0x7bff),
        (Type::Bf16, 0x7f7f, 0x7f80, 0x7f7f),
        (Type::F8e5m2, 0x7b, 0x7c, 0x7b),
        (Type::F8e4m3, 0x77, 0x78, 0x77),
        // The negative side saturates to the negative largest finite.
        (Type::F8e4m3, 0xf7, 0xf8, 0xf7),
    ];

    for (kind, largest, infinity, saturated) in cases {
        check(kind, RoundingMode::Rne, largest, largest, false, infinity);
        check(kind, RoundingMode::Rne, largest, largest, true, saturated);
    }

    // Rounding toward zero or toward negative infinity on a positive
    // overflow lands on the largest finite value already, so `sat`
    // changes nothing: the result is 0x77 either way.
    for rounding in [RoundingMode::Rtz, RoundingMode::Rdn] {
        check(Type::F8e4m3, rounding, 0x77, 0x77, false, 0x77);
        check(Type::F8e4m3, rounding, 0x77, 0x77, true, 0x77);
    }
}

#[test]
fn unsupported_types_are_rejected() {
    // A type the kernel does not compute on is unsupported, whether or not
    // the instruction would have rounded.
    let cases = [
        (Type::U64, RoundingMode::Rne),
        (Type::I8, RoundingMode::None),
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
        (Type::F8e4m3, 0x78, 0x38),
    ];

    for (kind, infinity, one) in cases {
        check(kind, RoundingMode::Rne, infinity, one, true, infinity);
    }
}
