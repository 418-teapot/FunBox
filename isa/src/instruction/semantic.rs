//! Strongly-typed semantic representation of ISA instructions.

use super::error::Error;
use super::spec::{
    ADD_RI, ADD_RR, BR, CMP_RI, CMP_RR, EXIT, LOAD, Operation, STORE,
};
use super::{Instruction, WordBuilder};
use crate::value::{
    AccessWidth, AddressSpace, CachePolicy, Condition, Extension, RoundingMode,
    Type, Value,
};

/// Predicate guard controlling whether an instruction takes effect.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Guard {
    /// Predicate register index (`0..PREDICATE_COUNT`).
    pub pred: u8,
    /// Whether the predicate condition is inverted (`@!pN`).
    pub inverted: bool,
}

/// Second operand of a binary instruction: either a GPR or a 32-bit
/// immediate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegOrImm {
    /// General-purpose register operand (`r0..r63`).
    Reg(u8),
    /// 32-bit immediate operand.
    Imm(u32),
}

/// Base-plus-offset memory address operand.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MemoryAddr {
    /// Address space of the memory access.
    pub space: AddressSpace,
    /// Base general-purpose register index (`0..GPR_COUNT`).
    pub base: u8,
    /// Signed 24-bit byte offset from the base register.
    pub offset: i32,
}

/// Strongly-typed semantic representation of an instruction of the ISA.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SemanticInst {
    /// Add two typed operands (`rd = add[.rounding][.sat] rs1, rhs : ty`).
    Add {
        /// Destination general-purpose register index.
        rd: u8,
        /// First source general-purpose register index.
        rs1: u8,
        /// Second operand (register or 32-bit immediate).
        rhs: RegOrImm,
        /// Operand type.
        ty: Type,
        /// Floating-point rounding mode.
        rounding: RoundingMode,
        /// Whether saturation is enabled.
        sat: bool,
    },
    /// Compare two typed operands into a predicate
    /// (`pd = cmp.cond rs1, rhs : ty`).
    Cmp {
        /// Destination predicate register index.
        pd: u8,
        /// First source general-purpose register index.
        rs1: u8,
        /// Second operand (register or 32-bit immediate).
        rhs: RegOrImm,
        /// Operand type.
        ty: Type,
        /// Comparison condition code.
        cond: Condition,
    },
    /// Predicated load from memory
    /// (`[@[!]pred] rd = load[.cache] addr : width/ext`).
    Load {
        /// Predicate guard.
        guard: Guard,
        /// Destination general-purpose register index.
        rd: u8,
        /// Memory address operand.
        addr: MemoryAddr,
        /// Access width.
        width: AccessWidth,
        /// Widening extension.
        ext: Extension,
        /// Cache policy.
        cache: CachePolicy,
    },
    /// Predicated store to memory
    /// (`[@[!]pred] addr = store[.cache] rs : width`).
    Store {
        /// Predicate guard.
        guard: Guard,
        /// Memory address operand.
        addr: MemoryAddr,
        /// Source general-purpose register index.
        rs: u8,
        /// Access width.
        width: AccessWidth,
        /// Cache policy.
        cache: CachePolicy,
    },
    /// Predicated relative branch (`[@[!]pred] br offset`).
    Br {
        /// Predicate guard.
        guard: Guard,
        /// Signed instruction-count offset.
        offset: i32,
    },
    /// Unconditional halt (`exit`).
    Exit,
}

impl Instruction {
    /// Extracts the [`SemanticInst`] view of this instruction.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] if a required field is missing, invalid, or out of range.
    pub fn semantic(&self) -> Result<SemanticInst, Error> {
        match self.spec.operation {
            Operation::Add => self.decode_add(),
            Operation::Cmp => self.decode_cmp(),
            Operation::Load => self.decode_load(),
            Operation::Store => self.decode_store(),
            Operation::Br => self.decode_br(),
            Operation::Exit => Ok(SemanticInst::Exit),
        }
    }

    fn decode_add(&self) -> Result<SemanticInst, Error> {
        Ok(SemanticInst::Add {
            rd: require_gpr(self, "rd")?,
            rs1: require_gpr(self, "rs1")?,
            rhs: require_rhs(self)?,
            ty: require_field(self, "type", Self::type_of)?,
            rounding: require_field(self, "rounding", Self::rounding_of)?,
            sat: require_field(self, "sat", Self::flag_of)?,
        })
    }

    fn decode_cmp(&self) -> Result<SemanticInst, Error> {
        Ok(SemanticInst::Cmp {
            pd: require_predicate(self, "pd")?,
            rs1: require_gpr(self, "rs1")?,
            rhs: require_rhs(self)?,
            ty: require_field(self, "type", Self::type_of)?,
            cond: require_field(self, "cond", Self::condition_of)?,
        })
    }

    fn decode_load(&self) -> Result<SemanticInst, Error> {
        Ok(SemanticInst::Load {
            guard: require_guard(self)?,
            rd: require_gpr(self, "rd")?,
            addr: require_addr(self)?,
            width: require_field(self, "width", Self::width_of)?,
            ext: require_field(self, "ext", Self::extension_of)?,
            cache: require_field(self, "cache", Self::cache_of)?,
        })
    }

    fn decode_store(&self) -> Result<SemanticInst, Error> {
        Ok(SemanticInst::Store {
            guard: require_guard(self)?,
            addr: require_addr(self)?,
            rs: require_gpr(self, "rs")?,
            width: require_field(self, "width", Self::width_of)?,
            cache: require_field(self, "cache", Self::cache_of)?,
        })
    }

    fn decode_br(&self) -> Result<SemanticInst, Error> {
        Ok(SemanticInst::Br {
            guard: require_guard(self)?,
            offset: require_field(self, "offset", Self::offset_of)?,
        })
    }
}

impl SemanticInst {
    /// Encodes this semantic instruction into an [`Instruction`] with zeroed reserved bits.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] if an operand index, offset, space, or cache policy is invalid.
    pub fn encode(self) -> Result<Instruction, Error> {
        match self {
            Self::Add {
                rd,
                rs1,
                rhs,
                ty,
                rounding,
                sat,
            } => {
                let spec = match rhs {
                    RegOrImm::Reg(_) => &ADD_RR,
                    RegOrImm::Imm(_) => &ADD_RI,
                };
                let builder = spec
                    .builder()
                    .set("type", Value::Type(ty))?
                    .set("rounding", Value::Rounding(rounding))?
                    .set("sat", Value::Flag(sat))?
                    .set("rd", Value::Gpr(usize::from(rd)))?
                    .set("rs1", Value::Gpr(usize::from(rs1)))?;
                set_rhs(builder, rhs)?.build()
            }
            Self::Cmp {
                pd,
                rs1,
                rhs,
                ty,
                cond,
            } => {
                let spec = match rhs {
                    RegOrImm::Reg(_) => &CMP_RR,
                    RegOrImm::Imm(_) => &CMP_RI,
                };
                let builder = spec
                    .builder()
                    .set("type", Value::Type(ty))?
                    .set("cond", Value::Condition(cond))?
                    .set("pd", Value::Predicate(usize::from(pd)))?
                    .set("rs1", Value::Gpr(usize::from(rs1)))?;
                set_rhs(builder, rhs)?.build()
            }
            Self::Load {
                guard,
                rd,
                addr,
                width,
                ext,
                cache,
            } => {
                let builder = set_guard(LOAD.builder(), guard)?;
                let builder = set_addr(builder, addr)?;
                builder
                    .set("width", Value::Width(width))?
                    .set("cache", Value::Cache(cache))?
                    .set("rd", Value::Gpr(usize::from(rd)))?
                    .set("ext", Value::Extension(ext))?
                    .build()
            }
            Self::Store {
                guard,
                addr,
                rs,
                width,
                cache,
            } => {
                let builder = set_guard(STORE.builder(), guard)?;
                let builder = set_addr(builder, addr)?;
                builder
                    .set("width", Value::Width(width))?
                    .set("cache", Value::Cache(cache))?
                    .set("rs", Value::Gpr(usize::from(rs)))?
                    .build()
            }
            Self::Br { guard, offset } => set_guard(BR.builder(), guard)?
                .set("offset", Value::Offset(offset))?
                .build(),
            Self::Exit => EXIT.builder().build(),
        }
    }
}

fn require_field<T>(
    inst: &Instruction,
    name: &str,
    extract: impl FnOnce(&Instruction, &str) -> Option<T>,
) -> Result<T, Error> {
    if inst.spec().field(name).is_none() {
        return Err(Error::UnknownField(name.to_owned()));
    }
    extract(inst, name).ok_or(Error::InvalidEncoding)
}

fn require_gpr(inst: &Instruction, name: &str) -> Result<u8, Error> {
    let idx = require_field(inst, name, Instruction::gpr_of)?;
    u8::try_from(idx).map_err(|_| Error::RegisterOutOfRange(name.to_owned()))
}

fn require_predicate(inst: &Instruction, name: &str) -> Result<u8, Error> {
    let idx = require_field(inst, name, Instruction::predicate_of)?;
    u8::try_from(idx).map_err(|_| Error::RegisterOutOfRange(name.to_owned()))
}

fn require_rhs(inst: &Instruction) -> Result<RegOrImm, Error> {
    if inst.spec().field("rs2").is_some() {
        Ok(RegOrImm::Reg(require_gpr(inst, "rs2")?))
    } else if inst.spec().field("imm").is_some() {
        Ok(RegOrImm::Imm(require_field(
            inst,
            "imm",
            Instruction::immediate_of,
        )?))
    } else {
        Err(Error::UnknownField("rs2".to_owned()))
    }
}

fn require_guard(inst: &Instruction) -> Result<Guard, Error> {
    Ok(Guard {
        pred: require_predicate(inst, "pred")?,
        inverted: require_field(inst, "pred_inv", Instruction::flag_of)?,
    })
}

fn require_addr(inst: &Instruction) -> Result<MemoryAddr, Error> {
    Ok(MemoryAddr {
        space: require_field(inst, "space", Instruction::space_of)?,
        base: require_gpr(inst, "base")?,
        offset: require_field(inst, "offset", Instruction::offset_of)?,
    })
}

fn set_rhs(builder: WordBuilder, rhs: RegOrImm) -> Result<WordBuilder, Error> {
    match rhs {
        RegOrImm::Reg(rs2) => builder.set("rs2", Value::Gpr(usize::from(rs2))),
        RegOrImm::Imm(imm) => builder.set("imm", Value::Immediate(imm)),
    }
}

fn set_guard(builder: WordBuilder, guard: Guard) -> Result<WordBuilder, Error> {
    builder
        .set("pred", Value::Predicate(usize::from(guard.pred)))?
        .set("pred_inv", Value::Flag(guard.inverted))
}

fn set_addr(
    builder: WordBuilder,
    addr: MemoryAddr,
) -> Result<WordBuilder, Error> {
    builder
        .set("space", Value::Space(addr.space))?
        .set("base", Value::Gpr(usize::from(addr.base)))?
        .set("offset", Value::Offset(addr.offset))
}
