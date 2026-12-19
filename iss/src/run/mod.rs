//! Step-by-step execution of a program.

use std::fmt;

use isa::Instruction;
use isa::bytecode::WIDTH;

use crate::execute::{ExecuteError, execute};
use crate::memory::{Memory, MemoryAccess};
use crate::regs::Regs;

pub use crate::execute::Writeback;

#[cfg(test)]
mod test;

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
    /// The write the instruction made, absent when no register is written, `rd`
    /// is `r0`, or `pd` is `pt`.
    pub writeback: Option<Writeback>,
    /// The memory access the instruction performed, if any.
    pub memory: Option<MemoryAccess>,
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

/// A program under execution: its register file, memory and step count.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Runner {
    regs: Regs,
    memory: Memory,
    step: usize,
}

impl Runner {
    /// A runner about to execute step zero with an empty memory.
    #[must_use]
    pub const fn reset() -> Self {
        Self::with_memory(Memory::new())
    }

    /// A runner about to execute step zero with preloaded `memory`.
    #[must_use]
    pub const fn with_memory(memory: Memory) -> Self {
        Self {
            regs: Regs::RESET,
            memory,
            step: 0,
        }
    }

    /// The register file as it stands after the executed steps.
    #[must_use]
    pub const fn regs(&self) -> &Regs {
        &self.regs
    }

    /// The memory attached to the runner.
    #[must_use]
    pub const fn memory(&self) -> &Memory {
        &self.memory
    }

    /// Executes `instruction` at the current step, then advances one step and
    /// the program counter by [`WIDTH`] bytes.
    ///
    /// # Errors
    ///
    /// Returns [`RunError`] when [`execute`] rejects the instruction; the
    /// register file, memory, the program counter and the step then stay as
    /// they were.
    pub fn step(
        &mut self,
        instruction: &Instruction,
    ) -> Result<Step, RunError> {
        let index = self.step;
        let offset = index * WIDTH;
        let pc = self.regs.read_pc();

        let effect = execute(instruction, &mut self.regs, &mut self.memory)
            .map_err(|source| RunError {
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
            writeback: effect.writeback,
            memory: effect.memory,
        })
    }
}
