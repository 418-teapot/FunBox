//! `fun-iss`: the instruction set simulator of the `FunBox` core.

use std::fs;
use std::io::{self, Write};
use std::process::ExitCode;

use isa::{Instruction, bytecode};
use iss::cli::{collect_dumps, load_memory, write_dumps};
use iss::memory::Memory;
use iss::run::{RunError, Runner};
use iss::trace::{TraceLine, serialize_jsonl};

mod args;

const USAGE: &str = "usage: fun-iss input.bin [--mem space:address=file]... [--dump-mem space:address:size=file]... -o trace.jsonl";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(report) => {
            let _ = writeln!(io::stderr(), "fun-iss: {report}");

            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args::Arguments {
        input,
        output,
        memory: memory_args,
        dumps,
    } = args::read(USAGE)?;
    let memory = load_memory(&memory_args)?;

    let bytes = fs::read(&input)
        .map_err(|error| format!("cannot read {}: {error}", input.display()))?;
    let instructions = bytecode::decode(&bytes)
        .map_err(|error| format!("{}: {error}", input.display()))?;
    let (trace, runner) = trace(&instructions, memory)
        .map_err(|error| format!("{}: {error}", input.display()))?;
    let text = serialize_jsonl(&trace)?;
    let dump_outputs = collect_dumps(runner.memory(), &dumps)?;

    fs::write(&output, &text).map_err(|error| {
        format!("cannot write {}: {error}", output.display())
    })?;
    write_dumps(dump_outputs)?;

    Ok(())
}

fn trace(
    instructions: &[Instruction],
    memory: Memory,
) -> Result<(Vec<TraceLine>, Runner), RunError> {
    let mut runner = Runner::with_memory(memory);
    let mut trace = Vec::with_capacity(instructions.len() + 1);

    for instruction in instructions {
        trace.push(TraceLine::from_step(&runner.step(instruction)?));
    }

    trace.push(TraceLine::from_regs(runner.regs()));

    Ok((trace, runner))
}
