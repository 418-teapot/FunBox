//! The instruction set of the `FunBox` core: its architectural state, types,
//! rounding modes, formats, instructions and encoding.
//!
//! [`asm`] reads and writes the assembly text of instructions, and [`bytecode`]
//! their binary form. An [`Instruction`] pairs the static definition of its
//! [`InstructionSpec`] with the 64-bit word that encodes it.

#![forbid(unused, clippy::multiple_crate_versions)]

pub mod asm;
pub mod bytecode;
pub mod scala;
pub mod verify;

mod instruction;
mod registers;
mod value;

#[cfg(test)]
mod test;

#[cfg(any(test, feature = "test-utils"))]
#[doc(hidden)]
pub mod test_utils;

pub use self::instruction::error::Error;
pub use self::instruction::format::{
    ElementKind, ElementSpec, FieldKind, FieldSpec, FormatSpec,
};
pub use self::instruction::spec::{
    INSTRUCTIONS, InstructionSpec, Operation, find,
};
pub use self::instruction::{Instruction, WordBuilder, decode};
pub use self::registers::{
    GPR_COUNT, GPR_ZERO, PC_BITS, PC_RESET, PREDICATE_COUNT, PREDICATE_TRUE,
    is_reserved_register_name,
};
pub use self::value::{
    AccessWidth, AddressSpace, CachePolicy, Condition, Extension, RoundingMode,
    Type, Value,
};
