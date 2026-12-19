//! Integer arithmetic and comparison kernels (`add` and `cmp`).
//!
//! An operand is read as the instruction's own type: only its low bits take
//! part, and the result is extended to 64 bits as the type requires.

use super::{ExecuteError, Operand};
use isa::{Condition, Type};

#[derive(Clone, Copy, Debug)]
struct Integer {
    bits: u32,
    signed: bool,
}

impl Integer {
    const fn of(kind: Type) -> Option<Self> {
        match kind.signedness() {
            Some(signed) => Some(Self {
                bits: kind.width(),
                signed,
            }),
            None => None,
        }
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
    ///
    /// A register already holds 64 bits, so only the mask applies to it; an
    /// immediate is sign-extended for a signed type and zero-extended for an
    /// unsigned one.
    fn operand(self, operand: Operand) -> u64 {
        let bits = match operand {
            Operand::Register(value) => value,
            Operand::Immediate(imm) => {
                if self.signed {
                    sign_extend(imm)
                } else {
                    u64::from(imm)
                }
            }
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

/// Adds two operands of `kind`, returning the zero-extended result bits.
///
/// # Errors
///
/// Returns [`ExecuteError::UnsupportedType`] for a type that is not an
/// integer type.
pub(super) fn add(
    kind: Type,
    lhs: Operand,
    rhs: Operand,
    sat: bool,
) -> Result<u64, ExecuteError> {
    Integer::of(kind).map_or(
        Err(ExecuteError::UnsupportedType(kind)),
        |integer| {
            Ok(integer.add(integer.operand(lhs), integer.operand(rhs), sat))
        },
    )
}

/// Compares two operands of `kind` under `cond`.
///
/// # Errors
///
/// Returns [`ExecuteError::UnsupportedType`] for a non-integer type, or
/// [`ExecuteError::UnsupportedCondition`] when `cond` is not an integer
/// comparison condition.
pub(super) fn cmp(
    kind: Type,
    cond: Condition,
    lhs: Operand,
    rhs: Operand,
) -> Result<bool, ExecuteError> {
    let Some(integer) = Integer::of(kind) else {
        return Err(ExecuteError::UnsupportedType(kind));
    };

    if !cond.is_int_supported() {
        return Err(ExecuteError::UnsupportedCondition(cond));
    }

    let lhs = integer.operand(lhs);
    let rhs = integer.operand(rhs);
    let ordering = if integer.signed {
        read_signed(integer.bits, lhs).cmp(&read_signed(integer.bits, rhs))
    } else {
        lhs.cmp(&rhs)
    };

    Ok(cond.matches(Some(ordering)))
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
