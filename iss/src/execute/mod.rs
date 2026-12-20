//! Execution of decoded instructions.

use std::fmt;

use isa::{
    AccessWidth, Condition, Extension, Instruction, Operation, RoundingMode,
    Type,
};

use crate::memory::{Memory, MemoryAccess, MemoryError, MemoryOp};
use crate::regs::{Regs, gpr_is_writable, predicate_is_writable};

mod float;
mod integer;

#[cfg(test)]
mod test;

/// Field names the operations of the ISA read.
const TYPE: &str = "type";
const ROUNDING: &str = "rounding";
const COND: &str = "cond";
const SAT: &str = "sat";
const PD: &str = "pd";
const RD: &str = "rd";
const RS: &str = "rs";
const RS1: &str = "rs1";
const RS2: &str = "rs2";
const IMM: &str = "imm";
const SPACE: &str = "space";
const WIDTH_FIELD: &str = "width";
const CACHE: &str = "cache";
const PRED: &str = "pred";
const PRED_INV: &str = "pred_inv";
const BASE: &str = "base";
const EXT: &str = "ext";
const OFFSET: &str = "offset";

/// The register write a successfully executed instruction performs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Writeback {
    /// A write to a general-purpose register (`r1..r63`).
    Gpr {
        /// The general-purpose register index.
        register: usize,
        /// The value the register holds after the write.
        value: u64,
    },
    /// A write to a predicate register (`p0..p6`).
    Predicate {
        /// The predicate register index.
        register: usize,
        /// The boolean value the predicate holds after the write.
        value: bool,
    },
}

/// Control-flow transition produced by executing one instruction.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ControlFlow {
    /// Advance sequentially to `pc + 8`.
    Next,
    /// Branch by signed instruction-count offset (`pc + offset * 8`).
    Branch(i32),
    /// Halt execution at the current PC.
    Halt,
}

/// Architectural effects produced by executing one instruction.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Effect {
    /// The register write performed, absent when no register is written, `rd` is
    /// `r0`, or `pd` is `pt`.
    pub writeback: Option<Writeback>,
    /// The memory access performed, absent when no memory is accessed.
    pub memory: Option<MemoryAccess>,
    /// Control-flow transition produced by the instruction.
    pub control: ControlFlow,
}

/// Error returned when an instruction cannot be executed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExecuteError {
    /// The type is not supported by the operation.
    UnsupportedType(Type),
    /// The condition is not supported by an integer comparison.
    UnsupportedCondition(Condition),
    /// A floating-point instruction carries no rounding mode.
    InvalidRounding(Type),
    /// The format of the instruction lacks a field its operation reads.
    MissingField(&'static str),
    /// Effective address computation overflowed 64-bit unsigned address space.
    AddressOverflow {
        /// Base register value.
        base: u64,
        /// Signed byte offset.
        offset: i32,
    },
    /// A memory operation failed.
    Memory(MemoryError),
    /// Program counter arithmetic overflowed or underflowed 64-bit address space.
    PcOverflow {
        /// Current program counter.
        pc: u64,
        /// Signed byte offset applied to `pc`.
        offset: i64,
    },
    /// Attempted to step after execution already halted via `exit`.
    AlreadyHalted,
}

impl From<MemoryError> for ExecuteError {
    fn from(error: MemoryError) -> Self {
        Self::Memory(error)
    }
}

impl fmt::Display for ExecuteError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedType(kind) => {
                write!(formatter, "unsupported type {kind:?}")
            }
            Self::UnsupportedCondition(cond) => {
                write!(formatter, "unsupported condition {cond:?}")
            }
            Self::InvalidRounding(kind) => {
                write!(formatter, "invalid rounding mode for {kind:?}")
            }
            Self::MissingField(name) => {
                write!(formatter, "the instruction has no {name} field")
            }
            Self::AddressOverflow { base, offset } => {
                write!(
                    formatter,
                    "address overflow computing {base:#018x} + ({offset})"
                )
            }
            Self::Memory(error) => error.fmt(formatter),
            Self::PcOverflow { pc, offset } => {
                write!(
                    formatter,
                    "program counter overflow computing {pc:#018x} + ({offset})"
                )
            }
            Self::AlreadyHalted => {
                write!(formatter, "runner has already halted")
            }
        }
    }
}

impl std::error::Error for ExecuteError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Memory(error) => Some(error),
            _ => None,
        }
    }
}

/// Executes `instruction` against `regs` and `memory`, returning its
/// architectural effects.
///
/// Integer arithmetic types ignore `rounding`; `sat` applies to integer and
/// floating-point types alike. A floating-point `add` instruction needs a
/// rounding mode. A `cmp` instruction writes its boolean result to `pd`. A
/// `load` instruction is guarded by its predicate and reads `memory` without
/// mutating it. A `store` instruction is guarded by its predicate and writes
/// to `memory`.
///
/// # Panics
///
/// Panics if a register or predicate index is outside the register file; a
/// decoded instruction never carries one.
///
/// # Errors
///
/// Returns [`ExecuteError`] when the instruction cannot be executed (invalid
/// rounding mode, unsupported type or condition, missing field, address
/// overflow, or memory error); `regs` and `memory` are left unchanged.
pub fn execute(
    instruction: &Instruction,
    regs: &mut Regs,
    memory: &mut Memory,
) -> Result<Effect, ExecuteError> {
    match instruction.spec().operation {
        Operation::Add => execute_add(instruction, regs),
        Operation::Load => execute_load(instruction, regs, memory),
        Operation::Store => execute_store(instruction, regs, memory),
        Operation::Cmp => execute_cmp(instruction, regs),
        Operation::Br => execute_br(instruction, regs),
        Operation::Exit => Ok(execute_exit()),
    }
}

fn execute_add(
    instruction: &Instruction,
    regs: &mut Regs,
) -> Result<Effect, ExecuteError> {
    let kind = instruction
        .type_of(TYPE)
        .ok_or(ExecuteError::MissingField(TYPE))?;
    let rounding = instruction
        .rounding_of(ROUNDING)
        .ok_or(ExecuteError::MissingField(ROUNDING))?;
    let sat = instruction
        .flag_of(SAT)
        .ok_or(ExecuteError::MissingField(SAT))?;
    let rd = instruction
        .gpr_of(RD)
        .ok_or(ExecuteError::MissingField(RD))?;
    let lhs = Operand::Register(
        regs.read_gpr(
            instruction
                .gpr_of(RS1)
                .ok_or(ExecuteError::MissingField(RS1))?,
        ),
    );
    let rhs = read_rhs(instruction, regs)?;
    let value = add(kind, rounding, lhs, rhs, sat)?;

    Ok(Effect {
        writeback: write_gpr_effect(regs, rd, value),
        memory: None,
        control: ControlFlow::Next,
    })
}

fn execute_cmp(
    instruction: &Instruction,
    regs: &mut Regs,
) -> Result<Effect, ExecuteError> {
    let kind = instruction
        .type_of(TYPE)
        .ok_or(ExecuteError::MissingField(TYPE))?;
    let cond = instruction
        .condition_of(COND)
        .ok_or(ExecuteError::MissingField(COND))?;
    let pd = instruction
        .predicate_of(PD)
        .ok_or(ExecuteError::MissingField(PD))?;
    let lhs = Operand::Register(
        regs.read_gpr(
            instruction
                .gpr_of(RS1)
                .ok_or(ExecuteError::MissingField(RS1))?,
        ),
    );
    let rhs = read_rhs(instruction, regs)?;
    let result = cmp(kind, cond, lhs, rhs)?;

    Ok(Effect {
        writeback: write_predicate_effect(regs, pd, result),
        memory: None,
        control: ControlFlow::Next,
    })
}

fn read_rhs(
    instruction: &Instruction,
    regs: &Regs,
) -> Result<Operand, ExecuteError> {
    instruction.gpr_of(RS2).map_or_else(
        || {
            instruction
                .immediate_of(IMM)
                .map(Operand::Immediate)
                .ok_or(ExecuteError::MissingField(RS2))
        },
        |rs2| Ok(Operand::Register(regs.read_gpr(rs2))),
    )
}

fn read_guard_predicate(
    instruction: &Instruction,
    regs: &Regs,
) -> Result<bool, ExecuteError> {
    let pred = instruction
        .predicate_of(PRED)
        .ok_or(ExecuteError::MissingField(PRED))?;
    let pred_inv = instruction
        .flag_of(PRED_INV)
        .ok_or(ExecuteError::MissingField(PRED_INV))?;

    Ok(regs.read_predicate(pred) ^ pred_inv)
}

fn execute_load(
    instruction: &Instruction,
    regs: &mut Regs,
    memory: &Memory,
) -> Result<Effect, ExecuteError> {
    if !read_guard_predicate(instruction, regs)? {
        return Ok(Effect {
            writeback: None,
            memory: None,
            control: ControlFlow::Next,
        });
    }

    let space = instruction
        .space_of(SPACE)
        .ok_or(ExecuteError::MissingField(SPACE))?;
    let width = instruction
        .width_of(WIDTH_FIELD)
        .ok_or(ExecuteError::MissingField(WIDTH_FIELD))?;
    let cache = instruction
        .cache_of(CACHE)
        .ok_or(ExecuteError::MissingField(CACHE))?;
    let rd = instruction
        .gpr_of(RD)
        .ok_or(ExecuteError::MissingField(RD))?;
    let base_reg = instruction
        .gpr_of(BASE)
        .ok_or(ExecuteError::MissingField(BASE))?;
    let ext = instruction
        .extension_of(EXT)
        .ok_or(ExecuteError::MissingField(EXT))?;
    let offset = instruction
        .offset_of(OFFSET)
        .ok_or(ExecuteError::MissingField(OFFSET))?;

    let address = effective_address(regs, base_reg, offset)?;

    let raw = memory.read(space, address, width)?;
    let widened = widen(raw, width, ext);

    Ok(Effect {
        writeback: write_gpr_effect(regs, rd, widened),
        memory: Some(MemoryAccess {
            op: MemoryOp::Read,
            space,
            address,
            width,
            value: raw,
            cache,
        }),
        control: ControlFlow::Next,
    })
}

fn execute_store(
    instruction: &Instruction,
    regs: &Regs,
    memory: &mut Memory,
) -> Result<Effect, ExecuteError> {
    if !read_guard_predicate(instruction, regs)? {
        return Ok(Effect {
            writeback: None,
            memory: None,
            control: ControlFlow::Next,
        });
    }

    let space = instruction
        .space_of(SPACE)
        .ok_or(ExecuteError::MissingField(SPACE))?;
    let width = instruction
        .width_of(WIDTH_FIELD)
        .ok_or(ExecuteError::MissingField(WIDTH_FIELD))?;
    let cache = instruction
        .cache_of(CACHE)
        .ok_or(ExecuteError::MissingField(CACHE))?;
    let base_reg = instruction
        .gpr_of(BASE)
        .ok_or(ExecuteError::MissingField(BASE))?;
    let rs = instruction
        .gpr_of(RS)
        .ok_or(ExecuteError::MissingField(RS))?;
    let offset = instruction
        .offset_of(OFFSET)
        .ok_or(ExecuteError::MissingField(OFFSET))?;

    let address = effective_address(regs, base_reg, offset)?;
    let value = truncate(regs.read_gpr(rs), width);

    memory.write(space, address, width, value)?;

    Ok(Effect {
        writeback: None,
        memory: Some(MemoryAccess {
            op: MemoryOp::Write,
            space,
            address,
            width,
            value,
            cache,
        }),
        control: ControlFlow::Next,
    })
}

fn execute_br(
    instruction: &Instruction,
    regs: &Regs,
) -> Result<Effect, ExecuteError> {
    let offset = instruction
        .offset_of(OFFSET)
        .ok_or(ExecuteError::MissingField(OFFSET))?;
    let control = if read_guard_predicate(instruction, regs)? {
        ControlFlow::Branch(offset)
    } else {
        ControlFlow::Next
    };

    Ok(Effect {
        writeback: None,
        memory: None,
        control,
    })
}

const fn execute_exit() -> Effect {
    Effect {
        writeback: None,
        memory: None,
        control: ControlFlow::Halt,
    }
}

fn effective_address(
    regs: &Regs,
    base_reg: usize,
    offset: i32,
) -> Result<u64, ExecuteError> {
    let base = regs.read_gpr(base_reg);

    base.checked_add_signed(i64::from(offset))
        .ok_or(ExecuteError::AddressOverflow { base, offset })
}

const fn truncate(value: u64, width: AccessWidth) -> u64 {
    match width {
        AccessWidth::W8 => value & 0xff,
        AccessWidth::W16 => value & 0xffff,
        AccessWidth::W32 => value & 0xffff_ffff,
        AccessWidth::W64 => value,
    }
}

const fn write_gpr_effect(
    regs: &mut Regs,
    register: usize,
    value: u64,
) -> Option<Writeback> {
    regs.write_gpr(register, value);

    if gpr_is_writable(register) {
        Some(Writeback::Gpr { register, value })
    } else {
        None
    }
}

const fn write_predicate_effect(
    regs: &mut Regs,
    register: usize,
    value: bool,
) -> Option<Writeback> {
    regs.write_predicate(register, value);

    if predicate_is_writable(register) {
        Some(Writeback::Predicate { register, value })
    } else {
        None
    }
}

const fn widen(value: u64, width: AccessWidth, ext: Extension) -> u64 {
    match ext {
        Extension::Zero => value,
        Extension::Sign => {
            let shift = u64::BITS - width.bits();
            let signed = i64::from_ne_bytes(value.to_ne_bytes());
            let extended = (signed << shift) >> shift;
            u64::from_ne_bytes(extended.to_ne_bytes())
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Operand {
    Register(u64),
    Immediate(u32),
}

impl Operand {
    fn unsigned_bits(self) -> u64 {
        match self {
            Self::Register(value) => value,
            Self::Immediate(imm) => u64::from(imm),
        }
    }
}

/// Adds two operands of `kind`, returning the zero-extended result bits.
fn add(
    kind: Type,
    rounding: RoundingMode,
    lhs: Operand,
    rhs: Operand,
    sat: bool,
) -> Result<u64, ExecuteError> {
    if kind.is_float() {
        return float::add(
            kind,
            rounding,
            lhs.unsigned_bits(),
            rhs.unsigned_bits(),
            sat,
        );
    }

    if kind.is_integer() {
        return integer::add(kind, lhs, rhs, sat);
    }

    // A type of no arithmetic class, `bool` today, adds to nothing; it must
    // not fall through to the integer addition of its width.
    Err(ExecuteError::UnsupportedType(kind))
}

fn cmp(
    kind: Type,
    cond: Condition,
    lhs: Operand,
    rhs: Operand,
) -> Result<bool, ExecuteError> {
    if kind.is_float() {
        return float::cmp(
            kind,
            cond,
            lhs.unsigned_bits(),
            rhs.unsigned_bits(),
        );
    }

    if kind.is_integer() {
        return integer::cmp(kind, cond, lhs, rhs);
    }

    Err(ExecuteError::UnsupportedType(kind))
}
