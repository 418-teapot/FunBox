//! Floating-point execution kernels.
//!
//! A kernel takes raw bit patterns of its target format, zero-extended to 64
//! bits, and returns the result the same way: the high bits of an operand are
//! ignored, and the bits above the format width of a result are zero.

use rustc_apfloat::ieee::{
    BFloat, Float8E5M2, Half, IeeeFloat, Semantics, Single,
};
use rustc_apfloat::{Float, Round, Status, StatusAnd};

use super::ExecuteError;
use crate::isa::{RoundingMode, Type};

/// E4M3: four exponent bits and three stored fraction bits.
///
/// Infinities use an all-ones exponent and zero fraction. `PRECISION` defaults
/// to `4`, including the implicit leading bit; the crate's `Float8E4M3FN` is a
/// different finite-only format.
struct Float8E4M3S;

impl Semantics for Float8E4M3S {
    const BITS: usize = 8;
    const EXP_BITS: usize = 4;
}

/// E4M3 values in the crate's compact 8-bit layout.
type Float8E4M3 = IeeeFloat<Float8E4M3S>;

/// TF32: an 8-bit exponent with a 10-bit significand.
///
/// The crate encodes sign, exponent and fraction back to back, so this format
/// is `1 + 8 + 10 = 19` bits wide and not an f32 word; [`Format`] bridges the
/// two, which is also where TF32 drops its low 13 bits.
struct Tf32;

impl Semantics for Tf32 {
    const BITS: usize = 19;
    const EXP_BITS: usize = 8;
    const PRECISION: usize = 11;
}

/// A floating-point format the kernels compute on.
trait Format: Float {
    /// Mask selecting the operand word bits the format occupies.
    const MASK: u64;

    /// Bit pattern of the positive quiet NaN every NaN result becomes.
    const CANONICAL_NAN: u64;

    fn read(word: u64) -> Self {
        Self::from_bits(widen(word & Self::MASK))
    }

    fn write(self) -> u64 {
        narrow(self.to_bits())
    }
}

impl Format for Single {
    const MASK: u64 = 0xffff_ffff;
    const CANONICAL_NAN: u64 = 0x7fc0_0000;
}

impl Format for Half {
    const MASK: u64 = 0xffff;
    const CANONICAL_NAN: u64 = 0x7e00;
}

impl Format for BFloat {
    const MASK: u64 = 0xffff;
    const CANONICAL_NAN: u64 = 0x7fc0;
}

impl Format for Float8E5M2 {
    const MASK: u64 = 0xff;
    const CANONICAL_NAN: u64 = 0x7e;
}

impl Format for Float8E4M3 {
    const MASK: u64 = 0xff;
    const CANONICAL_NAN: u64 = 0x7c;
}

impl Format for IeeeFloat<Tf32> {
    /// The f32 word bits a TF32 value keeps; the low 13 bits are ignored.
    const MASK: u64 = 0xffff_e000;
    const CANONICAL_NAN: u64 = 0x7fc0_0000;

    fn read(word: u64) -> Self {
        Self::from_bits(widen((word & Self::MASK) >> 13))
    }

    fn write(self) -> u64 {
        narrow(self.to_bits()) << 13
    }
}

fn widen(bits: u64) -> u128 {
    u128::from(bits)
}

/// Narrows an accumulator bit pattern; no format is wider than 32 bits, so the
/// upper bytes are known zero.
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
///
/// # Errors
///
/// Returns [`ExecuteError::UnsupportedType`] for a type that is not a
/// floating-point format, and [`ExecuteError::InvalidRounding`] for a
/// floating-point type that came without a rounding mode.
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
        Type::F8e5m2 => compute::<Float8E5M2>(kind, rounding, lhs, rhs, sat),
        Type::F8e4m3 => compute::<Float8E4M3>(kind, rounding, lhs, rhs, sat),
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

    Ok(finish(sum, sat))
}

/// Turns a raw sum into the result the ISA specifies.
///
/// A NaN result becomes the canonical NaN. With `sat`, an overflow becomes the
/// largest finite value of the same sign: [`Status::OVERFLOW`] is raised only
/// when a finite result left the format's range, so an infinity that came from
/// an infinity operand survives untouched. The remaining flags are ignored.
fn finish<F: Format>(sum: StatusAnd<F>, sat: bool) -> u64 {
    let StatusAnd { status, value } = sum;

    if value.is_nan() {
        return F::CANONICAL_NAN;
    }

    if sat && status.contains(Status::OVERFLOW) && value.is_infinite() {
        return F::largest().copy_sign(value).write();
    }

    value.write()
}
