//! Execution of decoded instructions.

use std::fmt;

use crate::isa::{Instruction, RoundingMode, Type};
use crate::regs::Regs;

mod float;
mod integer;

#[cfg(test)]
mod test;

/// Error returned when an instruction cannot be executed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExecuteError {
    /// The type is not supported by the operation.
    UnsupportedType(Type),
    /// A floating-point instruction carries no rounding mode.
    InvalidRounding(Type),
}

impl fmt::Display for ExecuteError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedType(kind) => {
                write!(formatter, "unsupported type {kind:?}")
            }
            Self::InvalidRounding(kind) => {
                write!(formatter, "invalid rounding mode for {kind:?}")
            }
        }
    }
}

impl std::error::Error for ExecuteError {}

/// Executes `instruction`, writing its result to `regs`.
///
/// Integer types ignore `rounding`; `sat` applies to integer and
/// floating-point types alike. A floating-point instruction needs a rounding
/// mode.
///
/// # Panics
///
/// Panics if a register index is outside the register file; a decoded
/// instruction never carries one.
///
/// # Errors
///
/// Returns [`ExecuteError::InvalidRounding`] for a floating-point instruction
/// without a rounding mode, and [`ExecuteError::UnsupportedType`] for a type
/// that adds to nothing; `regs` is left unchanged.
pub fn execute(
    instruction: Instruction,
    regs: &mut Regs,
) -> Result<(), ExecuteError> {
    let (kind, rounding, sat, rd, lhs, rhs) = match instruction {
        Instruction::Add {
            kind,
            rounding,
            sat,
            rd,
            rs1,
            rs2,
        } => (
            kind,
            rounding,
            sat,
            rd,
            Operand::Register(regs.read(rs1)),
            Operand::Register(regs.read(rs2)),
        ),
        Instruction::Addi {
            kind,
            rounding,
            sat,
            rd,
            rs1,
            imm,
        } => (
            kind,
            rounding,
            sat,
            rd,
            Operand::Register(regs.read(rs1)),
            Operand::Immediate(imm),
        ),
    };
    let value = add(kind, rounding, lhs, rhs, sat)?;

    regs.write(rd, value);

    Ok(())
}

#[derive(Clone, Copy, Debug)]
enum Operand {
    Register(u64),
    Immediate(u32),
}

impl Operand {
    fn unsigned_bits(self) -> u64 {
        match self {
            Self::Register(value) => value,
            Self::Immediate(imm) => u64::from(imm),
        }
    }
}

/// Adds two operands of `kind`, returning the zero-extended result bits.
fn add(
    kind: Type,
    rounding: RoundingMode,
    lhs: Operand,
    rhs: Operand,
    sat: bool,
) -> Result<u64, ExecuteError> {
    if kind.is_float() {
        return float::add(
            kind,
            rounding,
            lhs.unsigned_bits(),
            rhs.unsigned_bits(),
            sat,
        );
    }

    if kind.is_integer() {
        return integer::add(kind, lhs, rhs, sat);
    }

    // A type of no arithmetic class, `bool` today, adds to nothing; it must
    // not fall through to the integer addition of its width.
    Err(ExecuteError::UnsupportedType(kind))
}
