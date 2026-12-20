//! Execution of decoded instructions.

use std::fmt;

use isa::{
    AccessWidth, CachePolicy, Condition, Extension, Guard, Instruction,
    MemoryAddr, RegOrImm, RoundingMode, SemanticInst, Type,
};

use crate::memory::{Memory, MemoryAccess, MemoryError, MemoryOp};
use crate::regs::{Regs, gpr_is_writable, predicate_is_writable};

mod float;
mod integer;

#[cfg(test)]
mod test;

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
    /// The instruction could not be decoded into a valid semantic form.
    InvalidInstruction,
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
            Self::InvalidInstruction => {
                write!(formatter, "invalid instruction encoding")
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
/// rounding mode, unsupported type or condition, invalid instruction encoding,
/// address overflow, or memory error); `regs` and `memory` are left unchanged.
pub fn execute(
    instruction: &Instruction,
    regs: &mut Regs,
    memory: &mut Memory,
) -> Result<Effect, ExecuteError> {
    let semantic = instruction
        .semantic()
        .map_err(|_| ExecuteError::InvalidInstruction)?;

    match semantic {
        SemanticInst::Add {
            rd,
            rs1,
            rhs,
            ty,
            rounding,
            sat,
        } => execute_add(regs, rd, rs1, rhs, ty, rounding, sat),
        SemanticInst::Cmp {
            pd,
            rs1,
            rhs,
            ty,
            cond,
        } => execute_cmp(regs, pd, rs1, rhs, ty, cond),
        SemanticInst::Load {
            guard,
            rd,
            addr,
            width,
            ext,
            cache,
        } => {
            if !eval_guard(regs, guard) {
                return Ok(noop_effect());
            }
            execute_load(regs, memory, rd, addr, width, ext, cache)
        }
        SemanticInst::Store {
            guard,
            addr,
            rs,
            width,
            cache,
        } => {
            if !eval_guard(regs, guard) {
                return Ok(noop_effect());
            }
            execute_store(regs, memory, addr, rs, width, cache)
        }
        SemanticInst::Br { guard, offset } => {
            Ok(execute_br(regs, guard, offset))
        }
        SemanticInst::Exit => Ok(execute_exit()),
    }
}

fn execute_add(
    regs: &mut Regs,
    rd: u8,
    rs1: u8,
    rhs: RegOrImm,
    ty: Type,
    rounding: RoundingMode,
    sat: bool,
) -> Result<Effect, ExecuteError> {
    let lhs = Operand::Register(regs.read_gpr(usize::from(rs1)));
    let rhs_op = read_rhs(rhs, regs);
    let value = add(ty, rounding, lhs, rhs_op, sat)?;

    Ok(Effect {
        writeback: write_gpr_effect(regs, usize::from(rd), value),
        memory: None,
        control: ControlFlow::Next,
    })
}

fn execute_cmp(
    regs: &mut Regs,
    pd: u8,
    rs1: u8,
    rhs: RegOrImm,
    ty: Type,
    cond: Condition,
) -> Result<Effect, ExecuteError> {
    let lhs = Operand::Register(regs.read_gpr(usize::from(rs1)));
    let rhs_op = read_rhs(rhs, regs);
    let result = cmp(ty, cond, lhs, rhs_op)?;

    Ok(Effect {
        writeback: write_predicate_effect(regs, usize::from(pd), result),
        memory: None,
        control: ControlFlow::Next,
    })
}

fn read_rhs(rhs: RegOrImm, regs: &Regs) -> Operand {
    match rhs {
        RegOrImm::Reg(rs2) => {
            Operand::Register(regs.read_gpr(usize::from(rs2)))
        }
        RegOrImm::Imm(imm) => Operand::Immediate(imm),
    }
}

fn eval_guard(regs: &Regs, guard: Guard) -> bool {
    regs.read_predicate(usize::from(guard.pred)) ^ guard.inverted
}

const fn noop_effect() -> Effect {
    Effect {
        writeback: None,
        memory: None,
        control: ControlFlow::Next,
    }
}

fn execute_load(
    regs: &mut Regs,
    memory: &Memory,
    rd: u8,
    addr: MemoryAddr,
    width: AccessWidth,
    ext: Extension,
    cache: CachePolicy,
) -> Result<Effect, ExecuteError> {
    let address = effective_address(regs, addr)?;
    let raw = memory.read(addr.space, address, width)?;
    let widened = widen(raw, width, ext);

    Ok(Effect {
        writeback: write_gpr_effect(regs, usize::from(rd), widened),
        memory: Some(MemoryAccess {
            op: MemoryOp::Read,
            space: addr.space,
            address,
            width,
            value: raw,
            cache,
        }),
        control: ControlFlow::Next,
    })
}

fn execute_store(
    regs: &Regs,
    memory: &mut Memory,
    addr: MemoryAddr,
    rs: u8,
    width: AccessWidth,
    cache: CachePolicy,
) -> Result<Effect, ExecuteError> {
    let address = effective_address(regs, addr)?;
    let value = truncate(regs.read_gpr(usize::from(rs)), width);

    memory.write(addr.space, address, width, value)?;

    Ok(Effect {
        writeback: None,
        memory: Some(MemoryAccess {
            op: MemoryOp::Write,
            space: addr.space,
            address,
            width,
            value,
            cache,
        }),
        control: ControlFlow::Next,
    })
}

fn execute_br(regs: &Regs, guard: Guard, offset: i32) -> Effect {
    let control = if eval_guard(regs, guard) {
        ControlFlow::Branch(offset)
    } else {
        ControlFlow::Next
    };

    Effect {
        writeback: None,
        memory: None,
        control,
    }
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
    addr: MemoryAddr,
) -> Result<u64, ExecuteError> {
    let base = regs.read_gpr(usize::from(addr.base));

    base.checked_add_signed(i64::from(addr.offset)).ok_or(
        ExecuteError::AddressOverflow {
            base,
            offset: addr.offset,
        },
    )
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
