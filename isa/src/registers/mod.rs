//! The architectural state of the core: its general-purpose registers, its
//! predicates and its program counter.

#[cfg(test)]
mod test;

/// Number of general-purpose registers in the register file of the core.
pub const GPR_COUNT: usize = 64;

/// The general-purpose register that always reads as zero.
pub const GPR_ZERO: usize = 0;

/// Number of predicate registers of the core.
pub const PREDICATE_COUNT: usize = 8;

/// The predicate that always holds true, which assembly text spells `pt`.
pub const PREDICATE_TRUE: usize = 7;

/// Width of the program counter in bits.
///
/// The program counter is a byte address, so 2 to the power of [`PC_BITS`]
/// bytes of instruction memory are addressable.
pub const PC_BITS: u32 = 64;

/// The program counter of the reset core.
pub const PC_RESET: u64 = 0;
