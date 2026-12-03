//! Tests of the ISA crate.

mod asm;
mod binary;
mod codec;
mod spec;

use crate::InstructionSpec;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// The instruction the ISA must define under `name`.
fn spec(
    name: &str,
) -> Result<&'static InstructionSpec, Box<dyn std::error::Error>> {
    crate::find(name).ok_or_else(|| -> Box<dyn std::error::Error> {
        format!("the ISA lacks {name}").into()
    })
}
