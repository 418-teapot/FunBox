//! The values that the fields of an instruction word carry: the types,
//! rounding modes and memory vocabulary of the ISA, and the operands of its
//! instructions.

mod condition;
pub use self::condition::Condition;

mod rounding;
pub use self::rounding::RoundingMode;

mod memory;
pub use self::memory::{
    AccessWidth, AddressSpace, CachePolicy, Extension, offset_bounds,
    offset_code, offset_from_code,
};

mod r#type;
pub use self::r#type::Type;

#[cfg(test)]
mod test;

/// The value of one field of a word.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Value {
    /// A type of the ISA.
    Type(Type),
    /// A rounding mode of the ISA.
    Rounding(RoundingMode),
    /// A comparison condition code of the ISA.
    Condition(Condition),
    /// A one-bit flag.
    Flag(bool),
    /// The index of a general-purpose register.
    Gpr(usize),
    /// The index of a predicate.
    Predicate(usize),
    /// An immediate value.
    Immediate(u32),
    /// An address space of the ISA.
    Space(AddressSpace),
    /// An access width of the ISA.
    Width(AccessWidth),
    /// A cache policy of the ISA.
    Cache(CachePolicy),
    /// A widening extension of the ISA.
    Extension(Extension),
    /// A signed byte offset.
    Offset(i32),
}
