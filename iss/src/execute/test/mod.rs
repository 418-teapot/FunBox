//! Tests for the execution of decoded instructions.

mod float;
mod integer;

use crate::isa::{Instruction, RoundingMode, Type};

fn add(
    kind: Type,
    sat: bool,
    rd: usize,
    rs1: usize,
    rs2: usize,
) -> Instruction {
    Instruction::Add {
        kind,
        rounding: RoundingMode::None,
        sat,
        rd,
        rs1,
        rs2,
    }
}

fn addi(kind: Type, sat: bool, rd: usize, rs1: usize, imm: u32) -> Instruction {
    Instruction::Addi {
        kind,
        rounding: RoundingMode::None,
        sat,
        rd,
        rs1,
        imm,
    }
}
