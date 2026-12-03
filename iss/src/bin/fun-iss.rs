//! `fun-iss`: the instruction set simulator of the `FunBox` core.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::process::ExitCode;

use isa::{Instruction, asm, binary};
use iss::regs::{COUNT, Regs};
use iss::run::{RunError, Runner, Step, Writeback};
use serde::Serialize;
use serde::ser::{SerializeMap, Serializer};

mod args;

const USAGE: &str = "usage: fun-iss input.bin -o trace.jsonl";

enum Line {
    Step {
        step: usize,
        offset: usize,
        word: String,
        asm: String,
        writes: BTreeMap<String, String>,
    },
    Final {
        regs: Vec<String>,
    },
}

impl Line {
    fn step(step: &Step) -> Self {
        let mut writes = BTreeMap::new();

        // A write to `r0` is discarded by the register file, so it is absent.
        if let Some(Writeback { register, value }) = step.writeback {
            writes.insert(format!("r{register}"), hex(value));
        }

        Self::Step {
            step: step.step,
            offset: step.offset,
            word: hex(step.instruction.word()),
            asm: asm::text(&step.instruction),
            writes,
        }
    }

    fn final_state(regs: &Regs) -> Self {
        Self::Final {
            regs: (0..COUNT).map(|index| hex(regs.read(index))).collect(),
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
                word,
                asm,
                writes,
            } => {
                let mut line = serializer.serialize_map(Some(6))?;

                line.serialize_entry("kind", "step")?;
                line.serialize_entry("step", step)?;
                line.serialize_entry("offset", offset)?;
                line.serialize_entry("word", word)?;
                line.serialize_entry("asm", asm)?;
                line.serialize_entry("writes", writes)?;
                line.end()
            }
            Self::Final { regs } => {
                let mut line = serializer.serialize_map(Some(2))?;

                line.serialize_entry("kind", "final")?;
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
    let args::Arguments { input, output } = args::read(USAGE)?;
    let bytes = fs::read(&input)
        .map_err(|error| format!("cannot read {}: {error}", input.display()))?;
    let instructions = binary::decode(&bytes)
        .map_err(|error| format!("{}: {error}", input.display()))?;
    let trace = trace(&instructions)
        .map_err(|error| format!("{}: {error}", input.display()))?;
    let text = jsonl(&trace)?;

    fs::write(&output, &text)
        .map_err(|error| format!("cannot write {}: {error}", output.display()))
}

fn trace(instructions: &[Instruction]) -> Result<Vec<Line>, RunError> {
    let mut runner = Runner::reset();
    let mut trace = Vec::with_capacity(instructions.len() + 1);

    for instruction in instructions {
        trace.push(Line::step(&runner.step(instruction)?));
    }

    trace.push(Line::final_state(runner.regs()));

    Ok(trace)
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
