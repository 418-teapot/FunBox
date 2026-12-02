//! Tests for the ISA table, its parser, and its codec.

mod codec;
mod parser;

use crate::isa::Isa;
use crate::isa::spec::InstructionSpec;

/// Shorthand for a test that only reports an error.
type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Returns the table entry `isa` holds under `name`.
fn spec_of<'a>(isa: &'a Isa, name: &str) -> Option<&'a InstructionSpec> {
    isa.instructions.iter().find(|spec| spec.name == name)
}
