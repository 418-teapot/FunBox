//! Tests for the register file.

use super::{COUNT, Regs};

fn pattern(index: usize) -> u64 {
    let value = index as u64;

    value
        .wrapping_mul(0x0101_0101_0101_0101)
        .wrapping_add(0x00ff_00ff)
}

#[test]
fn every_register_starts_at_zero() {
    let regs = Regs::RESET;

    for index in 0..COUNT {
        assert_eq!(regs.read(index), 0, "r{index} did not start at zero");
    }
}

#[test]
fn writable_registers_round_trip_their_value() {
    let mut regs = Regs::RESET;

    for index in 1..COUNT {
        regs.write(index, pattern(index));
    }

    for index in 1..COUNT {
        assert_eq!(regs.read(index), pattern(index), "r{index} lost its value");
    }
}

#[test]
fn zero_register_ignores_writes() {
    let mut regs = Regs::RESET;

    regs.write(0, u64::MAX);
    regs.write(0, pattern(7));

    assert_eq!(regs.read(0), 0);
}
