//! `fun-iss`: the instruction set simulator of the `FunBox` core.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::process::ExitCode;

use isa::{Instruction, asm, bytecode};
use iss::memory::{Memory, MemoryAccess};
use iss::regs::{GPR_COUNT, PREDICATE_COUNT, Regs};
use iss::run::{RunError, Runner, Step, Writeback};
use serde::Serialize;
use serde::ser::{SerializeMap, Serializer};

mod args;

const USAGE: &str = "usage: fun-iss input.bin [--mem space:address=file]... [--dump-mem space:address:size=file]... -o trace.jsonl";

struct MemoryRecord {
    op: &'static str,
    space: &'static str,
    address: String,
    width: usize,
    value: String,
    cache: &'static str,
}

impl MemoryRecord {
    fn from_access(access: MemoryAccess) -> Self {
        let width = access.width.bytes();
        let value =
            format!("{:0hex_width$x}", access.value, hex_width = width * 2);

        Self {
            op: access.op.name(),
            space: access.space.name(),
            address: hex(access.address),
            width,
            value,
            cache: access.cache.name(),
        }
    }
}

impl Serialize for MemoryRecord {
    fn serialize<S: Serializer>(
        &self,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let mut entry = serializer.serialize_map(Some(6))?;

        entry.serialize_entry("op", self.op)?;
        entry.serialize_entry("space", self.space)?;
        entry.serialize_entry("address", &self.address)?;
        entry.serialize_entry("width", &self.width)?;
        entry.serialize_entry("value", &self.value)?;
        entry.serialize_entry("cache", self.cache)?;
        entry.end()
    }
}

enum Line {
    Step {
        step: usize,
        offset: usize,
        pc: String,
        word: String,
        asm: String,
        writes: BTreeMap<String, String>,
        memory: Vec<MemoryRecord>,
    },
    Final {
        pc: String,
        preds: Vec<bool>,
        regs: Vec<String>,
    },
}

impl Line {
    fn step(step: &Step) -> Self {
        let mut writes = BTreeMap::new();

        if let Some(Writeback { register, value }) = step.writeback {
            writes.insert(format!("r{register}"), hex(value));
        }

        let memory = step
            .memory
            .into_iter()
            .map(MemoryRecord::from_access)
            .collect();

        Self::Step {
            step: step.step,
            offset: step.offset,
            pc: hex(step.pc),
            word: hex(step.instruction.word()),
            asm: asm::text(&step.instruction),
            writes,
            memory,
        }
    }

    fn final_state(regs: &Regs) -> Self {
        Self::Final {
            pc: hex(regs.read_pc()),
            preds: (0..PREDICATE_COUNT)
                .map(|index| regs.read_predicate(index))
                .collect(),
            regs: (0..GPR_COUNT)
                .map(|index| hex(regs.read_gpr(index)))
                .collect(),
        }
    }
}

impl Serialize for Line {
    fn serialize<S: Serializer>(
        &self,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match self {
            Self::Step {
                step,
                offset,
                pc,
                word,
                asm,
                writes,
                memory,
            } => {
                let mut line = serializer.serialize_map(Some(8))?;

                line.serialize_entry("kind", "step")?;
                line.serialize_entry("step", step)?;
                line.serialize_entry("offset", offset)?;
                line.serialize_entry("pc", pc)?;
                line.serialize_entry("word", word)?;
                line.serialize_entry("asm", asm)?;
                line.serialize_entry("writes", writes)?;
                line.serialize_entry("memory", memory)?;
                line.end()
            }
            Self::Final { pc, preds, regs } => {
                let mut line = serializer.serialize_map(Some(4))?;

                line.serialize_entry("kind", "final")?;
                line.serialize_entry("pc", pc)?;
                line.serialize_entry("preds", preds)?;
                line.serialize_entry("regs", regs)?;
                line.end()
            }
        }
    }
}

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
    let mut memory = Memory::new();

    for region in memory_args {
        let data = fs::read(&region.file).map_err(|error| {
            format!("cannot read {}: {error}", region.file.display())
        })?;

        memory
            .load(region.space, region.address, &data)
            .map_err(|error| format!("{}: {error}", region.file.display()))?;
    }

    let bytes = fs::read(&input)
        .map_err(|error| format!("cannot read {}: {error}", input.display()))?;
    let instructions = bytecode::decode(&bytes)
        .map_err(|error| format!("{}: {error}", input.display()))?;
    let (trace, runner) = trace(&instructions, memory)
        .map_err(|error| format!("{}: {error}", input.display()))?;
    let text = jsonl(&trace)?;
    let mut dump_outputs = Vec::with_capacity(dumps.len());

    for dump in dumps {
        let data = runner
            .memory()
            .read_bytes(dump.space, dump.address, dump.size)
            .map_err(|error| format!("{}: {error}", dump.file.display()))?;

        dump_outputs.push((dump.file, data));
    }

    fs::write(&output, &text).map_err(|error| {
        format!("cannot write {}: {error}", output.display())
    })?;

    for (file, data) in dump_outputs {
        fs::write(&file, &data).map_err(|error| {
            format!("cannot write {}: {error}", file.display())
        })?;
    }

    Ok(())
}

fn trace(
    instructions: &[Instruction],
    memory: Memory,
) -> Result<(Vec<Line>, Runner), RunError> {
    let mut runner = Runner::with_memory(memory);
    let mut trace = Vec::with_capacity(instructions.len() + 1);

    for instruction in instructions {
        trace.push(Line::step(&runner.step(instruction)?));
    }

    trace.push(Line::final_state(runner.regs()));

    Ok((trace, runner))
}

fn jsonl(trace: &[Line]) -> Result<String, String> {
    let mut text = String::new();

    for line in trace {
        let line = serde_json::to_string(line)
            .map_err(|error| format!("cannot serialize the trace: {error}"))?;

        text.push_str(&line);
        text.push('\n');
    }

    Ok(text)
}

fn hex(value: u64) -> String {
    format!("{value:016x}")
}
