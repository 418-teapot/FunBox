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

#[derive(Clone, Copy, Debug)]
struct Integer {
    bits: u32,
    signed: bool,
}

impl Integer {
    const fn of(kind: Type) -> Option<Self> {
        let (bits, signed) = match kind {
            Type::U64 => (64, false),
            Type::I64 => (64, true),
            Type::U32 => (32, false),
            Type::I32 => (32, true),
            Type::U16 => (16, false),
            Type::I16 => (16, true),
            Type::U8 => (8, false),
            Type::I8 => (8, true),
            _ => return None,
        };

        Some(Self { bits, signed })
    }

    /// `1 << 64` would overflow, so a 64-bit integer takes the whole word.
    const fn mask(self) -> u64 {
        if self.bits == 64 {
            u64::MAX
        } else {
            (1 << self.bits) - 1
        }
    }

    /// Reads `operand` as this type; only its low `bits` bits take part.
    fn operand(self, operand: Operand) -> u64 {
        let bits = if self.signed {
            operand.signed_bits()
        } else {
            operand.unsigned_bits()
        };

        bits & self.mask()
    }

    /// Adds two operands read as this type in its own width, wrapping or
    /// saturating, and extends the result to 64 bits.
    const fn add(self, lhs: u64, rhs: u64, sat: bool) -> u64 {
        if self.signed {
            self.add_signed(lhs, rhs, sat)
        } else {
            self.add_unsigned(lhs, rhs, sat)
        }
    }

    const fn add_signed(self, lhs: u64, rhs: u64, sat: bool) -> u64 {
        let lhs = read_signed(self.bits, lhs);
        let rhs = read_signed(self.bits, rhs);

        let sum = if sat {
            let max = i64::MAX >> (64 - self.bits);
            let min = !max;
            let sum = lhs.saturating_add(rhs);

            if sum > max {
                max
            } else if sum < min {
                min
            } else {
                sum
            }
        } else {
            read_signed(self.bits, to_bits(lhs.wrapping_add(rhs)))
        };

        to_bits(sum)
    }

    const fn add_unsigned(self, lhs: u64, rhs: u64, sat: bool) -> u64 {
        let mask = self.mask();

        if sat {
            let sum = lhs.saturating_add(rhs);

            if sum > mask { mask } else { sum }
        } else {
            lhs.wrapping_add(rhs) & mask
        }
    }
}

fn add_integer(
    kind: Type,
    rounding: RoundingMode,
    lhs: Operand,
    rhs: Operand,
    sat: bool,
) -> Result<u64, ExecuteError> {
    let Some(integer) = Integer::of(kind) else {
        return Err(rejection(kind, rounding));
    };

    Ok(integer.add(integer.operand(lhs), integer.operand(rhs), sat))
}

/// Returns the 64-bit two's complement bits of `imm` read as `i32`.
fn sign_extend(imm: u32) -> u64 {
    let value = i64::from(i32::from_ne_bytes(imm.to_ne_bytes()));

    to_bits(value)
}

const fn to_bits(value: i64) -> u64 {
    u64::from_ne_bytes(value.to_ne_bytes())
}

/// Reads the low `bits` bits of `value` as a signed integer.
const fn read_signed(bits: u32, value: u64) -> i64 {
    let shift = 64 - bits;

    i64::from_ne_bytes((value << shift).to_ne_bytes()) >> shift
}

fn rejection(kind: Type, rounding: RoundingMode) -> ExecuteError {
    if kind.is_float() && rounding == RoundingMode::None {
        ExecuteError::InvalidRounding(kind)
    } else {
        ExecuteError::UnsupportedType(kind)
    }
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

    fn add_result(kind: Type, sat: bool, lhs: u64, rhs: u64) -> u64 {
        let mut regs = Regs::RESET;

        regs.write(1, lhs);
        regs.write(2, rhs);

        let result = execute(add(kind, sat, 3, 1, 2), &mut regs);

        assert_eq!(
            result,
            Ok(()),
            "{kind:?} {lhs:#x} + {rhs:#x} (sat {sat}) failed"
        );

        regs.read(3)
    }

    fn addi_result(kind: Type, sat: bool, lhs: u64, imm: u32) -> u64 {
        let mut regs = Regs::RESET;

        regs.write(1, lhs);

        let result = execute(addi(kind, sat, 3, 1, imm), &mut regs);

        assert_eq!(
            result,
            Ok(()),
            "{kind:?} {lhs:#x} + {imm:#x} (sat {sat}) failed"
        );

        regs.read(3)
    }

    #[test]
    fn i8_addition_reads_the_low_byte_and_sign_extends() {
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
                add_result(Type::I8, sat, lhs, rhs),
                expected,
                "i8 {lhs:#x} + {rhs:#x} (sat {sat}) gave the wrong result"
            );
        }
    }

    #[test]
    fn i8_immediate_reads_the_low_byte_and_sign_extends() {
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
                addi_result(Type::I8, sat, lhs, imm),
                expected,
                "i8 {lhs:#x} + {imm:#x} (sat {sat}) gave the wrong result"
            );
        }
    }

    #[test]
    fn u8_addition_reads_the_low_byte_and_zero_extends() {
        let cases = [
            (0xabcd_ef01_2345_67ff_u64, 1_u64, false, 0_u64),
            (0xabcd_ef01_2345_6700, 1, true, 1),
        ];

        for (lhs, rhs, sat, expected) in cases {
            assert_eq!(
                add_result(Type::U8, sat, lhs, rhs),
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
                addi_result(Type::U8, sat, lhs, imm),
                expected,
                "u8 {lhs:#x} + {imm:#x} (sat {sat}) gave the wrong result"
            );
        }
    }

    #[test]
    fn i16_addition_reads_the_low_halfword_and_sign_extends() {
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
                add_result(Type::I16, sat, lhs, rhs),
                expected,
                "i16 {lhs:#x} + {rhs:#x} (sat {sat}) gave the wrong result"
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
                addi_result(Type::I16, sat, lhs, imm),
                expected,
                "i16 {lhs:#x} + {imm:#x} (sat {sat}) gave the wrong result"
            );
        }
    }

    #[test]
    fn u16_addition_reads_the_low_halfword_and_zero_extends() {
        let cases = [
            (0xffff_u64, 0xffff_u64, false, 0xfffe_u64),
            (0x1234_5678_9abc_0000, 1, true, 1),
            (0xffff_ffff_0000_ffff, 1, false, 0),
        ];

        for (lhs, rhs, sat, expected) in cases {
            assert_eq!(
                add_result(Type::U16, sat, lhs, rhs),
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
                addi_result(Type::U16, sat, lhs, imm),
                expected,
                "u16 {lhs:#x} + {imm:#x} (sat {sat}) gave the wrong result"
            );
        }
    }

    #[test]
    fn i32_addition_reads_the_low_word_and_sign_extends() {
        let cases = [
            (0x7fff_ffff_u64, 1_u64, false, 0xffff_ffff_8000_0000_u64),
            (0x7fff_ffff, 1, true, 0x7fff_ffff),
            (0xdead_beef_8000_0000, 0x8000_0000, false, 0),
            (0x8000_0000, 0x8000_0000, true, 0xffff_ffff_8000_0000),
        ];

        for (lhs, rhs, sat, expected) in cases {
            assert_eq!(
                add_result(Type::I32, sat, lhs, rhs),
                expected,
                "i32 {lhs:#x} + {rhs:#x} (sat {sat}) gave the wrong result"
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
                addi_result(Type::I32, sat, lhs, imm),
                expected,
                "i32 {lhs:#x} + {imm:#x} (sat {sat}) gave the wrong result"
            );
        }
    }

    #[test]
    fn u32_addition_reads_the_low_word_and_zero_extends() {
        let cases = [
            (0xffff_ffff_u64, 1_u64, false, 0_u64),
            (0x1234_5678_0000_0000, 1, true, 1),
            (0x1234_5678_ffff_ffff, 2, false, 1),
        ];

        for (lhs, rhs, sat, expected) in cases {
            assert_eq!(
                add_result(Type::U32, sat, lhs, rhs),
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
                addi_result(Type::U32, sat, lhs, imm),
                expected,
                "u32 {lhs:#x} + {imm:#x} (sat {sat}) gave the wrong result"
            );
        }
    }
}
