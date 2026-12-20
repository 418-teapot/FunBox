//! Step-by-step execution of a program.

use std::fmt;

use isa::Instruction;
use isa::bytecode::WIDTH;

use crate::execute::{ControlFlow, ExecuteError, execute};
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
    /// Byte address of the executed instruction.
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
    /// Whether this instruction halted execution (`exit`).
    pub halted: bool,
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

/// Error returned when running a full instruction slice fails.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProgramError {
    /// Program counter is not aligned to instruction width.
    UnalignedPc {
        /// Zero-based step index at which the unaligned PC was observed.
        step: usize,
        /// Unaligned program counter value.
        pc: u64,
    },
    /// Program counter fell outside the instruction slice without executing
    /// `exit`.
    PcOutOfBounds {
        /// Zero-based step index at which fetch went out of bounds.
        step: usize,
        /// Out-of-bounds program counter value.
        pc: u64,
        /// Total byte length of the instruction slice.
        program_bytes: u64,
    },
    /// An instruction step failed during execution.
    Step(RunError),
}

impl From<RunError> for ProgramError {
    fn from(error: RunError) -> Self {
        Self::Step(error)
    }
}

impl fmt::Display for ProgramError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnalignedPc { step, pc } => {
                write!(
                    formatter,
                    "step {step}: unaligned program counter {pc:#018x}"
                )
            }
            Self::PcOutOfBounds {
                step,
                pc,
                program_bytes,
            } => {
                write!(
                    formatter,
                    "step {step}: program counter {pc:#018x} out of bounds \
                     (program size {program_bytes} bytes, missing `exit`?)"
                )
            }
            Self::Step(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for ProgramError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Step(error) => Some(error),
            Self::UnalignedPc { .. } | Self::PcOutOfBounds { .. } => None,
        }
    }
}

/// A program under execution: its register file, memory, step count, and halt
/// state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Runner {
    regs: Regs,
    memory: Memory,
    step: usize,
    halted: bool,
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
            halted: false,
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

    /// Whether execution has halted via `exit`.
    #[must_use]
    pub const fn is_halted(&self) -> bool {
        self.halted
    }

    /// Executes `instruction` at the current PC and updates step count, halt
    /// state, and PC according to the instruction's [`ControlFlow`].
    ///
    /// # Errors
    ///
    /// Returns [`RunError`] when the runner has already halted, when
    /// [`execute`] rejects the instruction, or when updating PC overflows or
    /// underflows 64-bit unsigned address space; state stays unchanged.
    pub fn step(
        &mut self,
        instruction: &Instruction,
    ) -> Result<Step, RunError> {
        let index = self.step;
        let pc = self.regs.read_pc();
        let offset = usize::try_from(pc).map_err(|_| RunError {
            step: index,
            offset: usize::MAX,
            instruction: *instruction,
            source: ExecuteError::PcOverflow { pc, offset: 0 },
        })?;

        if self.halted {
            return Err(RunError {
                step: index,
                offset,
                instruction: *instruction,
                source: ExecuteError::AlreadyHalted,
            });
        }

        let effect = execute(instruction, &mut self.regs, &mut self.memory)
            .map_err(|source| RunError {
                step: index,
                offset,
                instruction: *instruction,
                source,
            })?;

        let (next_pc, halted) = match effect.control {
            ControlFlow::Next => {
                const STEP_BYTES: i64 = 8;
                const { assert!(WIDTH == 8) };
                let next = pc.checked_add(WIDTH as u64).ok_or(RunError {
                    step: index,
                    offset,
                    instruction: *instruction,
                    source: ExecuteError::PcOverflow {
                        pc,
                        offset: STEP_BYTES,
                    },
                })?;
                (next, false)
            }
            ControlFlow::Branch(branch_offset) => {
                const STEP_BYTES: i64 = 8;
                const { assert!(WIDTH == 8) };
                let delta = i64::from(branch_offset) * STEP_BYTES;
                let next = pc.checked_add_signed(delta).ok_or(RunError {
                    step: index,
                    offset,
                    instruction: *instruction,
                    source: ExecuteError::PcOverflow { pc, offset: delta },
                })?;
                (next, false)
            }
            ControlFlow::Halt => (pc, true),
        };

        self.step = index + 1;
        self.halted = halted;
        if !halted {
            self.regs.write_pc(next_pc);
        }

        Ok(Step {
            step: index,
            offset,
            pc,
            instruction: *instruction,
            writeback: effect.writeback,
            memory: effect.memory,
            halted,
        })
    }

    /// Executes `instructions` starting from the current PC until `exit` halts
    /// execution, passing each retired [`Step`] to `on_step`.
    ///
    /// # Errors
    ///
    /// Returns [`ProgramError`] if PC becomes unaligned, falls outside
    /// `instructions` without executing `exit`, or an instruction step fails.
    pub fn run_each(
        &mut self,
        instructions: &[Instruction],
        mut on_step: impl FnMut(&Step),
    ) -> Result<(), ProgramError> {
        let instr_bytes = WIDTH as u64;
        let program_bytes =
            (instructions.len() as u64).saturating_mul(instr_bytes);

        loop {
            let pc = self.regs.read_pc();
            if !pc.is_multiple_of(instr_bytes) {
                return Err(ProgramError::UnalignedPc {
                    step: self.step,
                    pc,
                });
            }

            let instruction = usize::try_from(pc / instr_bytes)
                .ok()
                .and_then(|idx| instructions.get(idx))
                .ok_or(ProgramError::PcOutOfBounds {
                    step: self.step,
                    pc,
                    program_bytes,
                })?;

            let step = self.step(instruction)?;
            let halted = step.halted;
            on_step(&step);
            if halted {
                break;
            }
        }

        Ok(())
    }

    /// Executes `instructions` starting from the current PC until `exit` halts
    /// execution, collecting every retired [`Step`].
    ///
    /// # Errors
    ///
    /// Returns [`ProgramError`] if PC becomes unaligned, falls outside
    /// `instructions` without executing `exit`, or an instruction step fails.
    pub fn run(
        &mut self,
        instructions: &[Instruction],
    ) -> Result<Vec<Step>, ProgramError> {
        let mut steps = Vec::new();
        self.run_each(instructions, |step| steps.push(*step))?;
        Ok(steps)
    }
}
