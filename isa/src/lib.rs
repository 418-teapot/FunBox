//! The instruction set of the `FunBox` core: its types, rounding modes,
//! formats, instructions and encoding.
//!
//! [`asm`] reads and writes the assembly text of instructions, and [`binary`]
//! their binary form. An [`Instruction`] pairs the static definition of its
//! [`InstructionSpec`] with the 64-bit word that encodes it.

pub mod asm;
pub mod binary;

mod error;
mod format;
mod instruction;
mod rounding;
mod spec;
mod r#type;

#[cfg(test)]
mod test;

#[cfg(any(test, feature = "test-utils"))]
#[doc(hidden)]
pub mod test_utils;

pub use self::error::Error;
pub use self::format::{FieldKind, FieldSpec, FormatSpec};
pub use self::instruction::{Instruction, Value, WordBuilder, decode};
pub use self::rounding::RoundingMode;
pub use self::spec::{INSTRUCTIONS, InstructionSpec, Operation, find};
pub use self::r#type::Type;

/// Number of general-purpose registers in the register file of the core.
pub const GPR_COUNT: usize = 64;

/// The general-purpose register that always reads as zero.
pub const GPR_ZERO: usize = 0;

/// Number of predicate registers of the core.
pub const PREDICATE_COUNT: usize = 8;

/// The predicate that always holds true, which assembly text spells `pt`.
pub const PREDICATE_TRUE: usize = 7;
