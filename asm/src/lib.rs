//! Assembler, disassembler, and diagnostic verifier for the `FunBox` ISA.

#![forbid(unused, clippy::multiple_crate_versions)]

pub mod ast;
pub mod error;
pub mod span;
pub mod verify;

mod lexer;
mod lower;
mod parser;
mod printer;
mod sema;

#[cfg(test)]
mod test;

use isa::Instruction;

pub use self::ast::Program;
pub use self::error::{SourceError, SourceErrorKind};
pub use self::printer::{disassemble, text};
pub use self::span::{Span, Spanned};

/// Parses `FunBox` assembly `source` into an untyped [`Program`] AST.
///
/// # Errors
///
/// Returns a [`SourceError`] describing the first syntax error encountered.
pub fn parse(source: &str) -> Result<Program, SourceError> {
    parser::parse_program(source)
}

/// Assembles `source`, which holds standalone `^label:` lines and instructions.
///
/// # Errors
///
/// Returns a [`SourceError`] that states the line and the column of the text
/// that does not assemble.
pub fn assemble(source: &str) -> Result<Vec<Instruction>, SourceError> {
    let program = parser::parse_program(source)?;
    let lines: Vec<&str> = source.lines().collect();
    let checked =
        sema::check_program_with_specs(&program, &lines, isa::INSTRUCTIONS)?;
    lower::lower(&checked, &lines)
}
