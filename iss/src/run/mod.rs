//! Step-by-step execution of a program.

use std::fmt;

use isa::Instruction;
use isa::bytecode::WIDTH;

use crate::execute::{ExecuteError, RD, execute};
use crate::regs::{Regs, gpr_is_writable};

#[cfg(test)]
mod test;

/// The register write a successfully executed instruction performs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Writeback {
    /// The register that was written.
    pub register: usize,
    /// The value the register holds after the write.
    pub value: u64,
}

/// One successfully executed instruction.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Step {
    /// Position of the instruction in the program, counted from zero.
    pub step: usize,
    /// Byte offset of the instruction, [`WIDTH`] bytes per step.
    pub offset: usize,
    /// The program counter before the instruction executed: the byte address
    /// at which the instruction sat.
    pub pc: u64,
    /// The instruction that executed.
    pub instruction: Instruction,
    /// The write the instruction made, absent when `rd` is `r0`.
    pub writeback: Option<Writeback>,
}

/// Error returned when a step cannot execute its instruction.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RunError {
    /// Position of the failed instruction in the program, from zero.
    pub step: usize,
    /// Byte offset of the failed instruction.
    pub offset: usize,
    /// The instruction that failed.
    pub instruction: Instruction,
    /// The execution error of the instruction.
    pub source: ExecuteError,
}

impl fmt::Display for RunError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "step {} at byte offset {}: {}",
            self.step, self.offset, self.source
        )
    }
}

impl std::error::Error for RunError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

/// A program under execution: its register file and step count.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Runner {
    regs: Regs,
    step: usize,
}

impl Runner {
    /// A runner about to execute step zero.
    #[must_use]
    pub const fn reset() -> Self {
        Self {
            regs: Regs::RESET,
            step: 0,
        }
    }

    /// The register file as it stands after the executed steps.
    #[must_use]
    pub const fn regs(&self) -> &Regs {
        &self.regs
    }

    /// Executes `instruction` at the current step, then advances one step and
    /// the program counter by [`WIDTH`] bytes.
    ///
    /// # Errors
    ///
    /// Returns [`RunError`] when [`execute`] rejects the instruction; the
    /// register file, the program counter and the step then stay as they were.
    pub fn step(
        &mut self,
        instruction: &Instruction,
    ) -> Result<Step, RunError> {
        let index = self.step;
        let offset = index * WIDTH;
        let pc = self.regs.read_pc();

        execute(instruction, &mut self.regs).map_err(|source| RunError {
            step: index,
            offset,
            instruction: *instruction,
            source,
        })?;

        self.step = index + 1;
        self.regs.write_pc(pc + WIDTH as u64);

        Ok(Step {
            step: index,
            offset,
            pc,
            instruction: *instruction,
            writeback: self.writeback(instruction),
        })
    }

    fn writeback(&self, instruction: &Instruction) -> Option<Writeback> {
        let register = instruction.gpr_of(RD)?;

        if !gpr_is_writable(register) {
            return None;
        }

        Some(Writeback {
            register,
            value: self.regs.read_gpr(register),
        })
    }
}
