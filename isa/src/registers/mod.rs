//! The register file of the core: its general-purpose registers and its
//! predicates.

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
