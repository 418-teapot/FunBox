use super::{GPR_COUNT, PREDICATE_COUNT, Regs};
use isa::PREDICATE_TRUE;

fn pattern(index: usize) -> u64 {
    let value = index as u64;

    value
        .wrapping_mul(0x0101_0101_0101_0101)
        .wrapping_add(0x00ff_00ff)
}

#[test]
fn every_gpr_starts_at_zero() {
    let regs = Regs::RESET;

    for index in 0..GPR_COUNT {
        assert_eq!(regs.read_gpr(index), 0, "r{index} did not start at zero");
    }
}

#[test]
fn predicates_reset_to_false_except_pt() {
    let regs = Regs::RESET;
    let expected = [false, false, false, false, false, false, false, true];
    let reset: [bool; PREDICATE_COUNT] =
        std::array::from_fn(|index| regs.read_predicate(index));

    assert_eq!(reset, expected, "the predicates reset to the wrong values");
}

#[test]
fn writable_gprs_round_trip_their_value() {
    let mut regs = Regs::RESET;

    for index in 1..GPR_COUNT {
        regs.write_gpr(index, pattern(index));
    }

    for index in 1..GPR_COUNT {
        assert_eq!(
            regs.read_gpr(index),
            pattern(index),
            "r{index} lost its value"
        );
    }
}

#[test]
fn every_writable_predicate_round_trips_both_values() {
    let mut regs = Regs::RESET;

    for index in 0..PREDICATE_TRUE {
        regs.write_predicate(index, true);

        assert!(regs.read_predicate(index), "p{index} lost true");

        regs.write_predicate(index, false);

        assert!(!regs.read_predicate(index), "p{index} lost false");
    }
}

#[test]
fn true_predicate_ignores_writes() {
    let mut regs = Regs::RESET;

    for value in [false, true] {
        regs.write_predicate(PREDICATE_TRUE, value);

        assert!(
            regs.read_predicate(PREDICATE_TRUE),
            "pt took the value {value} it was written"
        );
    }
}

#[test]
fn zero_gpr_ignores_writes() {
    let mut regs = Regs::RESET;

    regs.write_gpr(0, u64::MAX);
    regs.write_gpr(0, pattern(7));

    assert_eq!(regs.read_gpr(0), 0);
}

#[test]
fn the_program_counter_starts_at_zero() {
    let regs = Regs::RESET;

    assert_eq!(regs.read_pc(), 0, "the program counter did not reset");
}

#[test]
fn the_program_counter_round_trips_its_value() {
    let mut regs = Regs::RESET;

    for value in [1, 8, 0x1000, u64::MAX] {
        regs.write_pc(value);

        assert_eq!(regs.read_pc(), value, "the program counter lost {value}");
    }
}
