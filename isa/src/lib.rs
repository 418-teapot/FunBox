//! The instruction set of the `FunBox` core: its architectural state, types,
//! rounding modes, formats, instructions and encoding.
//!
//! [`bytecode`] reads and writes the binary form of instructions. An
//! [`Instruction`] pairs the static definition of its [`InstructionSpec`] with
//! the 64-bit word that encodes it.

#![forbid(unused, clippy::multiple_crate_versions)]

pub mod bytecode;
pub mod doc;
pub mod scala;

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
    ElementKind, ElementSpec, FieldKind, FieldSpec, FormatSpec, GuardSpec,
    ModifierSpec, SlotSpec, SyntaxSpec,
};
pub use self::instruction::spec::{
    Category, INSTRUCTIONS, InstructionSpec, Opcode, Operation, find,
};
pub use self::instruction::{
    Guard, Instruction, MemoryAddr, RegOrImm, SemanticInst, WordBuilder, decode,
};
pub use self::registers::{
    GPR_COUNT, GPR_ZERO, PC_BITS, PC_RESET, PREDICATE_COUNT, PREDICATE_TRUE,
    is_reserved_gpr_name, is_reserved_predicate_name,
    is_reserved_register_name,
};
pub use self::value::{
    AccessWidth, AddressSpace, CachePolicy, Condition, Extension, RoundingMode,
    Type, Value, offset_bounds, offset_code, offset_from_code,
};
