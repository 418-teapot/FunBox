//! Tests for the execution of decoded instructions.

mod float;
mod integer;

use crate::execute::{ExecuteError, execute};
use crate::isa::{Instruction, RoundingMode, Type};
use crate::regs::Regs;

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

#[test]
fn bool_never_adds() {
    // Neither form may fall through to the integer addition of this width.
    let roundings = [
        RoundingMode::None,
        RoundingMode::Rne,
        RoundingMode::Rtz,
        RoundingMode::Rdn,
        RoundingMode::Rup,
        RoundingMode::Rmm,
    ];

    for rounding in roundings {
        let mut regs = Regs::RESET;
        let mut reference = Regs::RESET;

        regs.write(1, 1);
        regs.write(2, 1);
        reference.write(1, 1);
        reference.write(2, 1);

        let register_form = Instruction::Add {
            kind: Type::Bool,
            rounding,
            sat: false,
            rd: 3,
            rs1: 1,
            rs2: 2,
        };
        let immediate_form = Instruction::Addi {
            kind: Type::Bool,
            rounding,
            sat: true,
            rd: 3,
            rs1: 1,
            imm: 0xffff_ffff,
        };

        for (form, instruction) in
            [("add", register_form), ("addi", immediate_form)]
        {
            assert_eq!(
                execute(instruction, &mut regs),
                Err(ExecuteError::UnsupportedType(Type::Bool)),
                "{form} with {rounding:?} was accepted"
            );
            assert_eq!(
                regs, reference,
                "{form} with {rounding:?} changed a register"
            );
        }
    }
}
