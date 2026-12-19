//! Floating-point execution kernels.
//!
//! Operands carry format bits in a 64-bit word and ignore the bits above the
//! format width; results zero-extend.

use rustc_apfloat::ieee::{
    BFloat, Float8E5M2, Half, IeeeFloat, Semantics, Single,
};
use rustc_apfloat::{ExpInt, Float, Round, Status, StatusAnd};

use super::ExecuteError;
use isa::{Condition, RoundingMode, Type};

/// TF32: an 8-bit exponent with a 10-bit significand, packed by the crate to
/// 19 bits.
struct Tf32;

impl Semantics for Tf32 {
    const BITS: usize = 19;
    const EXP_BITS: usize = 8;
    const PRECISION: usize = 11;
}

struct Float6E3M2FN;

impl Semantics for Float6E3M2FN {
    const BITS: usize = 6;
    const EXP_BITS: usize = 3;
    // The all-ones exponent is finite, so every encoding is a value.
    const MAX_EXP: ExpInt = Self::IEEE_MAX_EXP + 1;
}

struct Float6E2M3FN;

impl Semantics for Float6E2M3FN {
    const BITS: usize = 6;
    const EXP_BITS: usize = 2;
    const MAX_EXP: ExpInt = Self::IEEE_MAX_EXP + 1;
}

struct Float4E2M1FN;

impl Semantics for Float4E2M1FN {
    const BITS: usize = 4;
    const EXP_BITS: usize = 2;
    const MAX_EXP: ExpInt = Self::IEEE_MAX_EXP + 1;
}

/// E4M3FN with a wider internal exponent so `rustc_apfloat` uses its normal
/// IEEE-754 path rather than `NonfiniteBehavior::NanOnly` (whose overflow
/// branches in 0.2.3 omit `round.negate_if(self.is_negative())`).
struct Float8E4M3FN;

impl Semantics for Float8E4M3FN {
    const BITS: usize = 9;
    const EXP_BITS: usize = 5;
    const PRECISION: usize = 4;
    const MIN_EXP: ExpInt = -6;
    const MAX_EXP: ExpInt = 8;
}

impl Float8E4M3FN {
    const NAN_MAG: u64 = 0x7f;
    const LARGEST_MAG: u64 = 0x7e;
}

struct Float8E4M3FNUZ;

impl Semantics for Float8E4M3FNUZ {
    const BITS: usize = 9;
    // One extra exponent bit, for an internal infinity the exchange layout
    // lacks.
    const EXP_BITS: usize = 5;
    const PRECISION: usize = 4;
    const MIN_EXP: ExpInt = -7;
    const MAX_EXP: ExpInt = 7;
}

impl Float8E4M3FNUZ {
    // The negative zero of the exchange layout, spent on its one NaN.
    const NAN_ENCODING: u64 = 0x80;
}

struct Float8E5M2FNUZ;

impl Semantics for Float8E5M2FNUZ {
    const BITS: usize = 9;
    const EXP_BITS: usize = 6;
    const PRECISION: usize = 3;
    const MIN_EXP: ExpInt = -15;
    const MAX_EXP: ExpInt = 15;
}

impl Float8E5M2FNUZ {
    const NAN_ENCODING: u64 = 0x80;
}

struct Float8E8M0FNU;

impl Semantics for Float8E8M0FNU {
    const BITS: usize = 10;
    // Nine exponent bits plus the sign the exchange scale has no room for.
    const EXP_BITS: usize = 9;
    // One significand bit leaves RNE no even candidate, so a tie rounds up.
    const PRECISION: usize = 1;
    const MIN_EXP: ExpInt = -127;
    const MAX_EXP: ExpInt = 127;
    // The default would shift by a negative count to place the quiet bit.
    const QNAN_SIGNIFICAND: u128 = 0;
}

impl Float8E8M0FNU {
    const NAN_ENCODING: u64 = 0xff;
}

/// A floating-point format the kernels compute on.
trait Format: Float {
    /// Mask selecting the operand word bits the format occupies.
    const MASK: u64;

    /// The positive quiet NaN every NaN result becomes; `None` without a NaN.
    const CANONICAL_NAN: Option<u64>;

    fn read(word: u64) -> Self {
        Self::from_bits(widen(word & Self::MASK))
    }

    fn write(self) -> u64 {
        narrow(self.to_bits())
    }

    fn finish(sum: StatusAnd<Self>, _round: Round, sat: bool) -> u64 {
        finish(sum, sat)
    }
}

impl Format for Single {
    const MASK: u64 = 0xffff_ffff;
    const CANONICAL_NAN: Option<u64> = Some(0x7fc0_0000);
}

impl Format for Half {
    const MASK: u64 = 0xffff;
    const CANONICAL_NAN: Option<u64> = Some(0x7e00);
}

impl Format for BFloat {
    const MASK: u64 = 0xffff;
    const CANONICAL_NAN: Option<u64> = Some(0x7fc0);
}

impl Format for Float8E5M2 {
    const MASK: u64 = 0xff;
    const CANONICAL_NAN: Option<u64> = Some(0x7e);
}

impl Format for IeeeFloat<Float8E4M3FN> {
    const MASK: u64 = 0xff;
    /// The positive canonical NaN output; 0x7f and 0xff both read as NaN.
    const CANONICAL_NAN: Option<u64> = Some(Float8E4M3FN::NAN_MAG);

    fn read(word: u64) -> Self {
        let exchange = low_byte(word & Self::MASK);

        if u64::from(exchange & 0x7f) == Float8E4M3FN::NAN_MAG {
            Self::NAN
        } else {
            Self::from_bits(widen(
                (u64::from(exchange) & 0x80) << 1
                    | (u64::from(exchange) & 0x7f),
            ))
        }
    }

    fn write(self) -> u64 {
        let internal = narrow(self.to_bits());

        (internal >> 1) & 0x80 | (internal & 0x7f)
    }

    fn finish(sum: StatusAnd<Self>, round: Round, sat: bool) -> u64 {
        let value = sum.value;
        if value.is_nan() {
            return Float8E4M3FN::NAN_MAG;
        }

        let internal = narrow(value.to_bits());
        let overflow =
            !value.is_finite() || (internal & 0x7f) == Float8E4M3FN::NAN_MAG;
        if overflow {
            let toward_zero = matches!(
                (round, value.is_negative()),
                (Round::TowardZero, _)
                    | (Round::TowardNegative, false)
                    | (Round::TowardPositive, true)
            );

            return if sat || toward_zero {
                (u64::from(value.is_negative()) << 7)
                    | Float8E4M3FN::LARGEST_MAG
            } else {
                Float8E4M3FN::NAN_MAG
            };
        }

        value.write()
    }
}

impl Format for IeeeFloat<Tf32> {
    /// The f32 word bits a TF32 value keeps; the low 13 bits are ignored.
    const MASK: u64 = 0xffff_e000;
    const CANONICAL_NAN: Option<u64> = Some(0x7fc0_0000);

    fn read(word: u64) -> Self {
        Self::from_bits(widen((word & Self::MASK) >> 13))
    }

    fn write(self) -> u64 {
        narrow(self.to_bits()) << 13
    }
}

const fn low_byte(word: u64) -> u8 {
    let [low, ..] = word.to_le_bytes();

    low
}

/// Reads an FNUZ encoding into a layout whose sign bit sits above the exponent.
fn read_fnuz<F: Float>(exchange: u8, nan_encoding: u64) -> F {
    if u64::from(exchange) == nan_encoding {
        F::NAN
    } else {
        F::from_bits(widen(
            (u64::from(exchange) & 0x80) << 1 | (u64::from(exchange) & 0x7f),
        ))
    }
}

fn write_fnuz<F: Float>(value: F, nan_encoding: u64) -> u64 {
    if !value.is_finite() {
        return nan_encoding;
    }

    if value.is_zero() {
        return 0x00;
    }

    let internal = narrow(value.to_bits());

    // The sign bit moves down into the exchange layout's top bit.
    (internal >> 1) & 0x80 | (internal & 0x7f)
}

impl Format for IeeeFloat<Float8E4M3FNUZ> {
    const MASK: u64 = 0xff;
    const CANONICAL_NAN: Option<u64> = Some(Float8E4M3FNUZ::NAN_ENCODING);

    fn read(word: u64) -> Self {
        read_fnuz(low_byte(word & Self::MASK), Float8E4M3FNUZ::NAN_ENCODING)
    }

    fn write(self) -> u64 {
        write_fnuz(self, Float8E4M3FNUZ::NAN_ENCODING)
    }
}

impl Format for IeeeFloat<Float8E5M2FNUZ> {
    const MASK: u64 = 0xff;
    const CANONICAL_NAN: Option<u64> = Some(Float8E5M2FNUZ::NAN_ENCODING);

    fn read(word: u64) -> Self {
        read_fnuz(low_byte(word & Self::MASK), Float8E5M2FNUZ::NAN_ENCODING)
    }

    fn write(self) -> u64 {
        write_fnuz(self, Float8E5M2FNUZ::NAN_ENCODING)
    }
}

impl Format for IeeeFloat<Float8E8M0FNU> {
    const MASK: u64 = 0xff;
    const CANONICAL_NAN: Option<u64> = Some(Float8E8M0FNU::NAN_ENCODING);

    fn read(word: u64) -> Self {
        let exchange = low_byte(word & Self::MASK);

        if u64::from(exchange) == Float8E8M0FNU::NAN_ENCODING {
            Self::NAN
        } else {
            // The encoding counts the exponent up from the smallest value.
            Self::SMALLEST.scalbn(ExpInt::from(exchange))
        }
    }

    fn write(self) -> u64 {
        if !self.is_finite() {
            return Float8E8M0FNU::NAN_ENCODING;
        }

        let Ok(offset) = u64::try_from(self.ilogb() - Self::MIN_EXP) else {
            // No sum of two values of the format is a zero.
            return Float8E8M0FNU::NAN_ENCODING;
        };

        offset
    }
}

impl Format for IeeeFloat<Float6E3M2FN> {
    const MASK: u64 = 0x3f;
    const CANONICAL_NAN: Option<u64> = None;
}

impl Format for IeeeFloat<Float6E2M3FN> {
    const MASK: u64 = 0x3f;
    const CANONICAL_NAN: Option<u64> = None;
}

impl Format for IeeeFloat<Float4E2M1FN> {
    const MASK: u64 = 0xf;
    const CANONICAL_NAN: Option<u64> = None;
}

fn widen(bits: u64) -> u128 {
    u128::from(bits)
}

/// Narrows the crate's `u128` pattern; no format is wider than 32 bits.
const fn narrow(bits: u128) -> u64 {
    let [b0, b1, b2, b3, b4, b5, b6, b7, ..] = bits.to_le_bytes();

    u64::from_le_bytes([b0, b1, b2, b3, b4, b5, b6, b7])
}

const fn round_of(rounding: RoundingMode) -> Option<Round> {
    Some(match rounding {
        RoundingMode::None => return None,
        RoundingMode::Rne => Round::NearestTiesToEven,
        RoundingMode::Rtz => Round::TowardZero,
        RoundingMode::Rdn => Round::TowardNegative,
        RoundingMode::Rup => Round::TowardPositive,
        RoundingMode::Rmm => Round::NearestTiesToAway,
    })
}

/// Adds two operands of `kind`, returning the zero-extended result bits.
pub(super) fn add(
    kind: Type,
    rounding: RoundingMode,
    lhs: u64,
    rhs: u64,
    sat: bool,
) -> Result<u64, ExecuteError> {
    match kind {
        Type::F32 => compute::<Single>(kind, rounding, lhs, rhs, sat),
        Type::Tf32 => compute::<IeeeFloat<Tf32>>(kind, rounding, lhs, rhs, sat),
        Type::F16 => compute::<Half>(kind, rounding, lhs, rhs, sat),
        Type::Bf16 => compute::<BFloat>(kind, rounding, lhs, rhs, sat),
        Type::F8e8m0fnu => {
            compute::<IeeeFloat<Float8E8M0FNU>>(kind, rounding, lhs, rhs, sat)
        }
        Type::F8e5m2 => compute::<Float8E5M2>(kind, rounding, lhs, rhs, sat),
        Type::F8e5m2fnuz => {
            compute::<IeeeFloat<Float8E5M2FNUZ>>(kind, rounding, lhs, rhs, sat)
        }
        Type::F8e4m3fn => {
            compute::<IeeeFloat<Float8E4M3FN>>(kind, rounding, lhs, rhs, sat)
        }
        Type::F8e4m3fnuz => {
            compute::<IeeeFloat<Float8E4M3FNUZ>>(kind, rounding, lhs, rhs, sat)
        }
        Type::F6e3m2fn => {
            compute::<IeeeFloat<Float6E3M2FN>>(kind, rounding, lhs, rhs, sat)
        }
        Type::F6e2m3fn => {
            compute::<IeeeFloat<Float6E2M3FN>>(kind, rounding, lhs, rhs, sat)
        }
        Type::F4e2m1fn => {
            compute::<IeeeFloat<Float4E2M1FN>>(kind, rounding, lhs, rhs, sat)
        }
        // A type of no floating-point class, `bool` today, adds to nothing.
        _ => Err(ExecuteError::UnsupportedType(kind)),
    }
}

fn compute<F: Format>(
    kind: Type,
    rounding: RoundingMode,
    lhs: u64,
    rhs: u64,
    sat: bool,
) -> Result<u64, ExecuteError> {
    let Some(round) = round_of(rounding) else {
        return Err(ExecuteError::InvalidRounding(kind));
    };

    let sum = F::read(lhs).add_r(F::read(rhs), round);

    Ok(F::finish(sum, round, sat))
}

/// Compares two floating-point operands of `kind` under `cond`.
pub(super) fn cmp(
    kind: Type,
    cond: Condition,
    lhs: u64,
    rhs: u64,
) -> Result<bool, ExecuteError> {
    Ok(match kind {
        Type::F32 => compare::<Single>(cond, lhs, rhs),
        Type::Tf32 => compare::<IeeeFloat<Tf32>>(cond, lhs, rhs),
        Type::F16 => compare::<Half>(cond, lhs, rhs),
        Type::Bf16 => compare::<BFloat>(cond, lhs, rhs),
        Type::F8e8m0fnu => compare::<IeeeFloat<Float8E8M0FNU>>(cond, lhs, rhs),
        Type::F8e5m2 => compare::<Float8E5M2>(cond, lhs, rhs),
        Type::F8e5m2fnuz => {
            compare::<IeeeFloat<Float8E5M2FNUZ>>(cond, lhs, rhs)
        }
        Type::F8e4m3fn => compare::<IeeeFloat<Float8E4M3FN>>(cond, lhs, rhs),
        Type::F8e4m3fnuz => {
            compare::<IeeeFloat<Float8E4M3FNUZ>>(cond, lhs, rhs)
        }
        Type::F6e3m2fn => compare::<IeeeFloat<Float6E3M2FN>>(cond, lhs, rhs),
        Type::F6e2m3fn => compare::<IeeeFloat<Float6E2M3FN>>(cond, lhs, rhs),
        Type::F4e2m1fn => compare::<IeeeFloat<Float4E2M1FN>>(cond, lhs, rhs),
        _ => return Err(ExecuteError::UnsupportedType(kind)),
    })
}

fn compare<F: Format>(cond: Condition, lhs: u64, rhs: u64) -> bool {
    let ordering = F::read(lhs).partial_cmp(&F::read(rhs));
    cond.matches(ordering)
}

/// Turns a raw sum into the result the ISA specifies.
fn finish<F: Format>(sum: StatusAnd<F>, sat: bool) -> u64 {
    let StatusAnd { status, value } = sum;
    let overflow = status.contains(Status::OVERFLOW);

    let Some(canonical_nan) = F::CANONICAL_NAN else {
        // Nothing to overflow to, so it saturates whatever `sat` says.
        return if value.is_finite() {
            value.write()
        } else {
            saturate(value)
        };
    };

    if value.is_nan() {
        // A finite overflow lands here as a NaN, and is what `sat` saturates.
        return if sat && overflow {
            saturate(value)
        } else {
            canonical_nan
        };
    }

    // A finite sum that left the range saturates; an exact infinity does not.
    if sat && overflow && value.is_infinite() {
        return saturate(value);
    }

    value.write()
}

/// The largest finite value of `value`'s sign.
fn saturate<F: Format>(value: F) -> u64 {
    F::largest().copy_sign(value).write()
}
