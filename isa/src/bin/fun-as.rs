//! `fun-as`: the assembler of the `FunBox` core.

use std::fs;
use std::io::{self, Write};
use std::process::ExitCode;

use isa::asm;

mod args;

const USAGE: &str = "usage: fun-as input.s -o output.bin";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(report) => {
            let _ = writeln!(io::stderr(), "fun-as: {report}");

            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args::Arguments { input, output } = args::read(USAGE)?;
    let source = fs::read_to_string(&input)
        .map_err(|error| format!("cannot read {}: {error}", input.display()))?;
    let instructions = asm::assemble(&source)
        .map_err(|error| format!("{}: {error}", input.display()))?;

    fs::write(&output, isa::bytecode::encode(&instructions))
        .map_err(|error| format!("cannot write {}: {error}", output.display()))
}
