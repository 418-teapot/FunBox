//! `fun-disasm`: the disassembler of the `FunBox` core.
//!
//! Reads the binary form of a program and writes its canonical assembly text,
//! and writes the output file only when every word of the input is an
//! instruction of the ISA.

use std::fs;
use std::io::{self, Write};
use std::process::ExitCode;

use isa::{asm, binary};

mod args;

/// The usage line of the command.
const USAGE: &str = "usage: fun-disasm input.bin -o output.s";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(report) => {
            let _ = writeln!(io::stderr(), "fun-disasm: {report}");

            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args::Arguments { input, output } = args::read(USAGE)?;
    let bytes = fs::read(&input)
        .map_err(|error| format!("cannot read {}: {error}", input.display()))?;
    let instructions = binary::decode(&bytes)
        .map_err(|error| format!("{}: {error}", input.display()))?;

    fs::write(&output, asm::disassemble(&instructions))
        .map_err(|error| format!("cannot write {}: {error}", output.display()))
}
