//! `fun-emu`: native Verilator emulator and lockstep comparator for `FunBox`.

use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use emu::args::{Command, DumpRegionArg, MemoryRegionArg, SimOptions};
use emu::rtl::{SimConfig, diff_program, run_program};
use emu::trace::serialize_jsonl;
use isa::{Instruction, bytecode};
use iss::memory::Memory;

fn main() -> ExitCode {
    match execute() {
        Ok(()) => ExitCode::SUCCESS,
        Err(report) => {
            let _ = writeln!(io::stderr(), "fun-emu: {report}");
            ExitCode::FAILURE
        }
    }
}

fn load_memory(regions: &[MemoryRegionArg]) -> Result<Memory, String> {
    let mut memory = Memory::new();
    for region in regions {
        let data = fs::read(&region.file).map_err(|error| {
            format!("cannot read {}: {error}", region.file.display())
        })?;
        memory
            .load(region.space, region.address, &data)
            .map_err(|error| format!("{}: {error}", region.file.display()))?;
    }
    Ok(memory)
}

fn collect_dumps(
    memory: &Memory,
    dumps: &[DumpRegionArg],
) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    let mut outputs = Vec::with_capacity(dumps.len());
    for dump in dumps {
        let data = memory
            .read_bytes(dump.space, dump.address, dump.size)
            .map_err(|error| format!("{}: {error}", dump.file.display()))?;
        outputs.push((dump.file.clone(), data));
    }
    Ok(outputs)
}

fn write_dumps(outputs: Vec<(PathBuf, Vec<u8>)>) -> Result<(), String> {
    for (file, data) in outputs {
        fs::write(&file, &data).map_err(|error| {
            format!("cannot write {}: {error}", file.display())
        })?;
    }
    Ok(())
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
