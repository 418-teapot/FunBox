//! Instruction set simulator of the `FunBox` core.

#![forbid(unused, clippy::multiple_crate_versions)]

pub mod cli;
pub mod execute;
pub mod memory;
pub mod regs;
pub mod run;
pub mod trace;
