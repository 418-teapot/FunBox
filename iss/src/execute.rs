//! Execution of decoded instructions.

use std::fmt;

use crate::isa::{Instruction, RoundingMode, Type};
use crate::regs::Regs;

/// Error returned when an instruction cannot be executed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExecuteError {
    /// This build does not implement the type.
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
/// Integer types ignore `rounding`.
///
/// # Panics
///
/// Panics if a register index is outside the register file; a decoded
/// instruction never carries one.
///
/// # Errors
///
/// Returns [`ExecuteError::UnsupportedType`] for a type that is not implemented
/// and [`ExecuteError::InvalidRounding`] for a floating-point instruction
/// without a rounding mode; `regs` is left unchanged.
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
            regs.read(rs1),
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
            regs.read(rs1),
            Operand::Immediate(imm),
        ),
    };
    let value = add_integer(kind, rounding, lhs, rhs, sat)?;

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

    fn signed_bits(self) -> u64 {
        match self {
            Self::Register(value) => value,
            Self::Immediate(imm) => sign_extend(imm),
        }
    }
}

/// Adds `lhs` to `rhs` as `kind`, or rejects the type.
fn add_integer(
    kind: Type,
    rounding: RoundingMode,
    lhs: u64,
    rhs: Operand,
    sat: bool,
) -> Result<u64, ExecuteError> {
    match kind {
        Type::U64 => Ok(add_u64(lhs, rhs.unsigned_bits(), sat)),
        Type::I64 => Ok(add_i64(lhs, rhs.signed_bits(), sat)),
        _ => Err(rejection(kind, rounding)),
    }
}

/// Returns the 64-bit two's complement bits of `imm` read as `i32`.
fn sign_extend(imm: u32) -> u64 {
    let value = i64::from(i32::from_ne_bytes(imm.to_ne_bytes()));

    u64::from_ne_bytes(value.to_ne_bytes())
}

fn rejection(kind: Type, rounding: RoundingMode) -> ExecuteError {
    if kind.is_float() && rounding == RoundingMode::None {
        ExecuteError::InvalidRounding(kind)
    } else {
        ExecuteError::UnsupportedType(kind)
    }
}

const fn add_u64(lhs: u64, rhs: u64, sat: bool) -> u64 {
    if sat {
        lhs.saturating_add(rhs)
    } else {
        lhs.wrapping_add(rhs)
    }
}

const fn add_i64(lhs: u64, rhs: u64, sat: bool) -> u64 {
    let lhs = i64::from_ne_bytes(lhs.to_ne_bytes());
    let rhs = i64::from_ne_bytes(rhs.to_ne_bytes());
    let sum = if sat {
        lhs.saturating_add(rhs)
    } else {
        lhs.wrapping_add(rhs)
    };

    u64::from_ne_bytes(sum.to_ne_bytes())
}

#[cfg(test)]
mod tests {
    use super::{ExecuteError, execute};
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

    fn addi(
        kind: Type,
        sat: bool,
        rd: usize,
        rs1: usize,
        imm: u32,
    ) -> Instruction {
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
    fn integer_addition_ignores_the_rounding_mode() {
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
            (Type::I64, i64_bits(i64::MAX), 1, 1, i64_bits(i64::MIN)),
        ];

        for rounding in roundings {
            for (kind, lhs, rhs, imm, expected) in cases {
                let mut regs = Regs::RESET;

                regs.write(1, lhs);
                regs.write(2, rhs);

                let register_form = Instruction::Add {
                    kind,
                    rounding,
                    sat: false,
                    rd: 3,
                    rs1: 1,
                    rs2: 2,
                };
                let immediate_form = Instruction::Addi {
                    kind,
                    rounding,
                    sat: false,
                    rd: 3,
                    rs1: 1,
                    imm,
                };

                assert_eq!(
                    execute(register_form, &mut regs),
                    Ok(()),
                    "{kind:?} {rounding:?} add failed"
                );
                assert_eq!(
                    regs.read(3),
                    expected,
                    "{kind:?} {rounding:?} add gave the wrong result"
                );
                assert_eq!(
                    execute(immediate_form, &mut regs),
                    Ok(()),
                    "{kind:?} {rounding:?} addi failed"
                );
                assert_eq!(
                    regs.read(3),
                    expected,
                    "{kind:?} {rounding:?} addi gave the wrong result"
                );
            }
        }
    }

    fn rejected_register_add(
        kind: Type,
        rounding: RoundingMode,
    ) -> Instruction {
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
    fn rejected_immediate_add(
        kind: Type,
        rounding: RoundingMode,
    ) -> Instruction {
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
    fn rejected_additions_leave_the_registers_unchanged() {
        let cases = [
            (
                Type::I32,
                RoundingMode::None,
                ExecuteError::UnsupportedType(Type::I32),
            ),
            (
                Type::U8,
                RoundingMode::Rne,
                ExecuteError::UnsupportedType(Type::U8),
            ),
            (
                Type::F32,
                RoundingMode::Rne,
                ExecuteError::UnsupportedType(Type::F32),
            ),
            (
                Type::F32,
                RoundingMode::None,
                ExecuteError::InvalidRounding(Type::F32),
            ),
        ];
        let forms = [
            (
                "add",
                rejected_register_add as fn(Type, RoundingMode) -> Instruction,
            ),
            ("addi", rejected_immediate_add),
        ];

        for (form, build) in forms {
            for (kind, rounding, expected) in cases {
                let mut regs = Regs::RESET;
                let mut reference = Regs::RESET;

                regs.write(1, 5);
                regs.write(2, 7);
                reference.write(1, 5);
                reference.write(2, 7);

                let result = execute(build(kind, rounding), &mut regs);

                assert_eq!(
                    result,
                    Err(expected),
                    "{form} {kind:?} {rounding:?} was accepted"
                );
                assert_eq!(
                    regs, reference,
                    "{form} {kind:?} {rounding:?} changed a register"
                );
            }
        }
    }

    #[test]
    fn overlapping_operands_read_the_original_values() {
        for (rd, rs1, rs2, expected) in
            [(1, 1, 2, 16_u64), (2, 1, 2, 16), (1, 1, 1, 14)]
        {
            let mut regs = Regs::RESET;

            regs.write(1, 7);
            regs.write(2, 9);

            let result =
                execute(add(Type::U64, false, rd, rs1, rs2), &mut regs);

            assert_eq!(result, Ok(()), "add r{rd}, r{rs1}, r{rs2} failed");
            assert_eq!(
                regs.read(rd),
                expected,
                "add r{rd}, r{rs1}, r{rs2} gave the wrong result"
            );
        }

        for (kind, rd, rs1, lhs, imm, expected) in [
            (Type::U64, 1, 1, 10_u64, 5_u32, 15_u64),
            (Type::U64, 3, 1, 10, 0xffff_ffff, 4_294_967_305),
            (Type::I64, 1, 1, 10, 0xffff_ffff, 9),
        ] {
            let mut regs = Regs::RESET;

            regs.write(1, lhs);

            let result = execute(addi(kind, false, rd, rs1, imm), &mut regs);

            assert_eq!(result, Ok(()), "{kind:?} addi r{rd}, r{rs1} failed");
            assert_eq!(
                regs.read(rd),
                expected,
                "{kind:?} addi r{rd}, r{rs1}, {imm:#x} gave the wrong result"
            );
        }
    }

    #[test]
    fn i64_addition_wraps_or_saturates() {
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

            regs.write(1, lhs_bits);
            regs.write(2, rhs_bits);

            let result = execute(add(Type::I64, sat, 3, 1, 2), &mut regs);

            assert_eq!(result, Ok(()), "{lhs} + {rhs} (sat {sat}) failed");
            assert_eq!(
                regs.read(3),
                u64::from_ne_bytes(expected.to_ne_bytes()),
                "{lhs} + {rhs} (sat {sat}) gave the wrong result"
            );
        }
    }

    #[test]
    fn u64_addition_wraps_or_saturates() {
        let cases = [
            (2_u64, 3_u64, false, 5_u64),
            (u64::MAX, 1, false, 0),
            (u64::MAX, 1, true, u64::MAX),
            (u64::MAX - 1, u64::MAX, false, u64::MAX - 2),
        ];

        for (lhs, rhs, sat, expected) in cases {
            let mut regs = Regs::RESET;

            regs.write(1, lhs);
            regs.write(2, rhs);

            let result = execute(add(Type::U64, sat, 3, 1, 2), &mut regs);

            assert_eq!(
                result,
                Ok(()),
                "{lhs:#x} + {rhs:#x} (sat {sat}) failed"
            );
            assert_eq!(
                regs.read(3),
                expected,
                "{lhs:#x} + {rhs:#x} (sat {sat}) gave the wrong result"
            );
        }
    }

    #[test]
    fn u64_immediate_zero_extends_and_wraps_or_saturates() {
        let cases = [
            (1_u64, 1_u32, false, 2_u64),
            (0, 0xffff_ffff, false, 0xffff_ffff),
            (1, 0x8000_0000, false, 0x8000_0001),
            (u64::MAX, 0xffff_ffff, false, 0xffff_fffe),
            (u64::MAX, 0xffff_ffff, true, u64::MAX),
        ];

        for (lhs, imm, sat, expected) in cases {
            let mut regs = Regs::RESET;

            regs.write(1, lhs);

            let result = execute(addi(Type::U64, sat, 3, 1, imm), &mut regs);

            assert_eq!(
                result,
                Ok(()),
                "{lhs:#x} + {imm:#x} (sat {sat}) failed"
            );
            assert_eq!(
                regs.read(3),
                expected,
                "{lhs:#x} + {imm:#x} (sat {sat}) gave the wrong result"
            );
        }
    }

    #[test]
    fn i64_immediate_sign_extends_and_wraps_or_saturates() {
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

            regs.write(1, u64::from_ne_bytes(lhs.to_ne_bytes()));

            let result = execute(addi(Type::I64, sat, 3, 1, imm), &mut regs);

            assert_eq!(result, Ok(()), "{lhs} + {imm:#x} (sat {sat}) failed");
            assert_eq!(
                regs.read(3),
                u64::from_ne_bytes(expected.to_ne_bytes()),
                "{lhs} + {imm:#x} (sat {sat}) gave the wrong result"
            );
        }
    }
}
