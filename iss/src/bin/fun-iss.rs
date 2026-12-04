//! `fun-iss`: the instruction set simulator of the `FunBox` core.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::process::ExitCode;

use isa::{Instruction, asm, bytecode};
use iss::regs::{GPR_COUNT, PREDICATE_COUNT, Regs};
use iss::run::{RunError, Runner, Step, Writeback};
use serde::Serialize;
use serde::ser::{SerializeMap, Serializer};

mod args;

const USAGE: &str = "usage: fun-iss input.bin -o trace.jsonl";

enum Line {
    Step {
        step: usize,
        offset: usize,
        pc: String,
        word: String,
        asm: String,
        writes: BTreeMap<String, String>,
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

        Self::Step {
            step: step.step,
            offset: step.offset,
            pc: hex(step.pc),
            word: hex(step.instruction.word()),
            asm: asm::text(&step.instruction),
            writes,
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
            } => {
                let mut line = serializer.serialize_map(Some(7))?;

                line.serialize_entry("kind", "step")?;
                line.serialize_entry("step", step)?;
                line.serialize_entry("offset", offset)?;
                line.serialize_entry("pc", pc)?;
                line.serialize_entry("word", word)?;
                line.serialize_entry("asm", asm)?;
                line.serialize_entry("writes", writes)?;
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
    let args::Arguments { input, output } = args::read(USAGE)?;
    let bytes = fs::read(&input)
        .map_err(|error| format!("cannot read {}: {error}", input.display()))?;
    let instructions = bytecode::decode(&bytes)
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
