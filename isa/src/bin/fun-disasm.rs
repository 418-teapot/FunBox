//! `fun-disasm`: the disassembler of the `FunBox` core.

use std::fs;
use std::io::{self, Write};
use std::process::ExitCode;

use isa::{asm, bytecode};

mod args;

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
    let args::Arguments { input, output } = args::read(USAGE, false)?;
    let output = output.ok_or_else(|| USAGE.to_owned())?;
    let bytes = fs::read(&input)
        .map_err(|error| format!("cannot read {}: {error}", input.display()))?;
    let instructions = bytecode::decode(&bytes)
        .map_err(|error| format!("{}: {error}", input.display()))?;

    fs::write(&output, asm::disassemble(&instructions))
        .map_err(|error| format!("cannot write {}: {error}", output.display()))
}
