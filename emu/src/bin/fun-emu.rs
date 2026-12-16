//! `fun-emu`: native Verilator emulator and lockstep comparator for `FunBox`.

use std::fs;
use std::io::{self, Write};
use std::process::ExitCode;

use emu::args::{Command, SimOptions};
use emu::rtl::{SimConfig, diff_program, run_program};
use isa::{Instruction, bytecode};
use iss::cli::{collect_dumps, load_memory, write_dumps};
use iss::memory::Memory;
use iss::trace::serialize_jsonl;

fn main() -> ExitCode {
    match execute() {
        Ok(()) => ExitCode::SUCCESS,
        Err(report) => {
            let _ = writeln!(io::stderr(), "fun-emu: {report}");
            ExitCode::FAILURE
        }
    }
}

fn load_program(
    sim: &SimOptions,
) -> Result<(Vec<Instruction>, Memory), String> {
    let memory = load_memory(&sim.memory)?;
    let bytes = fs::read(&sim.input).map_err(|error| {
        format!("cannot read {}: {error}", sim.input.display())
    })?;
    let instructions = bytecode::decode(&bytes)
        .map_err(|error| format!("{}: {error}", sim.input.display()))?;
    Ok((instructions, memory))
}

fn execute() -> Result<(), String> {
    let command = emu::args::read()?;
    let (sim, output) = match command {
        Command::Run { sim, output } => (sim, Some(output)),
        Command::Diff { sim } => (sim, None),
    };

    let (instructions, memory) = load_program(&sim)?;
    let cfg = SimConfig {
        delay: sim.delay,
        max_cycles: sim.max_cycles,
        vcd: sim.vcd,
    };

    if let Some(output_path) = output {
        let result = run_program(&instructions, memory, &cfg)?;
        let text = serialize_jsonl(&result.trace)?;
        let dump_outputs = collect_dumps(&result.memory, &sim.dumps)?;

        fs::write(&output_path, &text).map_err(|error| {
            format!("cannot write {}: {error}", output_path.display())
        })?;
        write_dumps(dump_outputs)?;
    } else {
        let result = diff_program(&instructions, memory, &cfg)?;
        let dump_outputs = collect_dumps(&result.memory, &sim.dumps)?;
        write_dumps(dump_outputs)?;
    }

    Ok(())
}
