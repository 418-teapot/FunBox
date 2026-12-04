//! Register file of the simulated core.

use isa::{GPR_ZERO, PC_RESET, PREDICATE_TRUE};

#[cfg(test)]
mod test;

pub use isa::{GPR_COUNT, PREDICATE_COUNT};

/// Whether a write to the general-purpose register at `index` takes effect.
///
/// An index past the file stays writable, so the write itself panics.
#[must_use]
pub(crate) const fn gpr_is_writable(index: usize) -> bool {
    index != GPR_ZERO
}

/// Whether a write to the predicate at `index` takes effect.
///
/// An index past the file stays writable, so the write itself panics.
#[must_use]
pub(crate) const fn predicate_is_writable(index: usize) -> bool {
    index != PREDICATE_TRUE
}

/// The predicate state of the reset file: only `pt` holds true.
const fn reset_predicates() -> [bool; PREDICATE_COUNT] {
    let mut predicates = [false; PREDICATE_COUNT];

    predicates[PREDICATE_TRUE] = true;

    predicates
}

/// A file of [`GPR_COUNT`] general-purpose registers, [`PREDICATE_COUNT`]
/// predicates and the program counter, in which `r0` and `pt` hold a slot but
/// ignore writes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Regs {
    gprs: [u64; GPR_COUNT],
    predicates: [bool; PREDICATE_COUNT],
    pc: u64,
}

impl Regs {
    /// Architectural reset state: every general-purpose register holds zero,
    /// `p0` to `p6` hold false, `pt` holds true, and the program counter
    /// holds [`isa::PC_RESET`].
    ///
    /// This is not a configurable default; the core always resets to it.
    pub const RESET: Self = Self {
        gprs: [0; GPR_COUNT],
        predicates: reset_predicates(),
        pc: PC_RESET,
    };

    /// The value of the general-purpose register `index`.
    ///
    /// # Panics
    ///
    /// Panics if `index` is out of range.
    #[must_use]
    pub const fn read_gpr(&self, index: usize) -> u64 {
        self.gprs[index]
    }

    /// Stores `value` in the general-purpose register `index`, unless that
    /// register discards writes.
    ///
    /// # Panics
    ///
    /// Panics if `index` is out of range.
    pub const fn write_gpr(&mut self, index: usize, value: u64) {
        if gpr_is_writable(index) {
            self.gprs[index] = value;
        }
    }

    /// The value of the predicate `index`.
    ///
    /// # Panics
    ///
    /// Panics if `index` is out of range.
    #[must_use]
    pub const fn read_predicate(&self, index: usize) -> bool {
        self.predicates[index]
    }

    /// Stores `value` in the predicate `index`, unless that predicate
    /// discards writes.
    ///
    /// # Panics
    ///
    /// Panics if `index` is out of range.
    pub const fn write_predicate(&mut self, index: usize, value: bool) {
        if predicate_is_writable(index) {
            self.predicates[index] = value;
        }
    }

    /// The program counter, a byte address of the next instruction.
    #[must_use]
    pub const fn read_pc(&self) -> u64 {
        self.pc
    }

    /// Stores `value` in the program counter.
    pub const fn write_pc(&mut self, value: u64) {
        self.pc = value;
    }
}
