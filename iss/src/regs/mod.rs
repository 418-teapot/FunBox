//! Register file of the simulated core.

use isa::REGISTER_COUNT;

#[cfg(test)]
mod test;

/// Number of registers in the file.
pub const COUNT: usize = REGISTER_COUNT;

const ZERO: usize = 0;

/// A file of [`COUNT`] registers; `r0` reads as `0` and ignores writes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Regs {
    slots: [u64; COUNT],
}

impl Regs {
    /// Architectural reset state: every slot holds zero.
    ///
    /// This is not a configurable default; the core always resets to it.
    pub const RESET: Self = Self { slots: [0; COUNT] };

    /// # Panics
    ///
    /// Panics if `index` is out of range.
    #[must_use]
    pub const fn read(&self, index: usize) -> u64 {
        self.slots[index]
    }

    /// # Panics
    ///
    /// Panics if `index` is out of range.
    pub const fn write(&mut self, index: usize, value: u64) {
        if index != ZERO {
            self.slots[index] = value;
        }
    }
}
