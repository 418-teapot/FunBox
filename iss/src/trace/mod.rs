//! JSONL execution trace serialization shared by `fun-iss`, `fun-emu`, and `fun-loader`.

use std::collections::BTreeMap;

use isa::{Instruction, asm};
use serde::Serialize;
use serde::ser::{SerializeMap, Serializer};

use crate::memory::MemoryAccess;
use crate::regs::{GPR_COUNT, PREDICATE_COUNT, Regs};
use crate::run::{Step, Writeback};

/// One memory access entry inside a `step` JSONL record.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MemoryRecord {
    op: &'static str,
    space: &'static str,
    address: String,
    width: usize,
    value: String,
    cache: &'static str,
}

impl MemoryRecord {
    /// Builds a trace record from an architectural [`MemoryAccess`].
    #[must_use]
    pub fn from_access(access: MemoryAccess) -> Self {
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

/// One line in the JSONL execution trace.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TraceLine {
    /// One retired instruction step (8 JSON fields).
    Step {
        /// Zero-based step index.
        step: usize,
        /// Byte offset of the instruction (`step * 8`).
        offset: usize,
        /// 16-hex-digit zero-padded program counter.
        pc: String,
        /// 16-hex-digit zero-padded instruction word.
        word: String,
        /// Canonical disassembly text.
        asm: String,
        /// Register writeback map (`r<N> -> 16-hex-digit value` or `p<N> -> "true"|"false"`).
        writes: BTreeMap<String, String>,
        /// Memory accesses performed by the instruction.
        memory: Vec<MemoryRecord>,
    },
    /// Final architectural state after program completion (4 JSON fields).
    Final {
        /// 16-hex-digit zero-padded final PC.
        pc: String,
        /// Predicate register values (`p0..pt`).
        preds: Vec<bool>,
        /// GPR values (`r0..r63`), each 16-hex-digit zero-padded.
        regs: Vec<String>,
    },
}

impl TraceLine {
    /// Constructs a `step` record from observed retirement outputs.
    #[must_use]
    pub fn step(
        step: usize,
        offset: usize,
        pc: u64,
        instruction: &Instruction,
        writeback: Option<Writeback>,
        memory: Option<MemoryAccess>,
    ) -> Self {
        let mut writes = BTreeMap::new();
        match writeback {
            Some(Writeback::Gpr { register, value }) => {
                writes.insert(format!("r{register}"), hex(value));
            }
            Some(Writeback::Predicate { register, value }) => {
                writes.insert(format!("p{register}"), value.to_string());
            }
            None => {}
        }

        let memory =
            memory.into_iter().map(MemoryRecord::from_access).collect();

        Self::Step {
            step,
            offset,
            pc: hex(pc),
            word: hex(instruction.word()),
            asm: asm::text(instruction),
            writes,
            memory,
        }
    }

    /// Constructs a `step` record directly from an ISS [`Step`].
    #[must_use]
    pub fn from_step(step: &Step) -> Self {
        Self::step(
            step.step,
            step.offset,
            step.pc,
            &step.instruction,
            step.writeback,
            step.memory,
        )
    }

    /// Constructs a `final` record from final PC, predicates, and GPR values.
    #[must_use]
    pub fn final_state(
        pc: u64,
        preds: &[bool; PREDICATE_COUNT],
        regs: &[u64; GPR_COUNT],
    ) -> Self {
        Self::Final {
            pc: hex(pc),
            preds: preds.to_vec(),
            regs: regs.iter().copied().map(hex).collect(),
        }
    }

    /// Constructs a `final` record directly from ISS [`Regs`].
    #[must_use]
    pub fn from_regs(regs: &Regs) -> Self {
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

impl Serialize for TraceLine {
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

/// Serializes `trace` into newline-terminated JSONL.
///
/// # Errors
///
/// Returns an error if serialization fails.
pub fn serialize_jsonl(trace: &[TraceLine]) -> Result<String, String> {
    let mut text = String::new();

    for line in trace {
        let encoded = serde_json::to_string(line)
            .map_err(|error| format!("cannot serialize the trace: {error}"))?;
        text.push_str(&encoded);
        text.push('\n');
    }

    Ok(text)
}

/// Formats `value` as 16 lowercase hexadecimal digits.
#[must_use]
pub fn hex(value: u64) -> String {
    format!("{value:016x}")
}

#[cfg(test)]
mod test {
    use super::*;
    use isa::test_utils::cmp;
    use isa::{Condition, Type};

    #[test]
    fn step_serializes_gpr_and_predicate_writebacks() -> Result<(), String> {
        let inst = cmp(Type::U64, Condition::Oeq, 0, 1, 2)
            .map_err(|err| err.to_string())?;
        let cases = [
            (
                Writeback::Predicate {
                    register: 0,
                    value: true,
                },
                r#""writes":{"p0":"true"}"#,
            ),
            (
                Writeback::Predicate {
                    register: 6,
                    value: false,
                },
                r#""writes":{"p6":"false"}"#,
            ),
            (
                Writeback::Gpr {
                    register: 3,
                    value: 0x2a,
                },
                r#""writes":{"r3":"000000000000002a"}"#,
            ),
        ];

        let trace: Vec<TraceLine> = cases
            .iter()
            .enumerate()
            .map(|(step, (wb, _))| {
                let offset = step * 8;
                let pc =
                    u64::try_from(offset).map_err(|err| err.to_string())?;
                Ok(TraceLine::step(step, offset, pc, &inst, Some(*wb), None))
            })
            .collect::<Result<_, String>>()?;

        let jsonl = serialize_jsonl(&trace)?;
        let lines: Vec<&str> = jsonl.lines().collect();
        assert_eq!(lines.len(), cases.len());
        for (line, (_, expected)) in lines.iter().zip(cases.iter()) {
            assert!(line.contains(expected), "unexpected line: {line}");
        }
        Ok(())
    }
}
