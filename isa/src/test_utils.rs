//! Instruction builders the tests of the ISA and of the simulator share.
//!
//! The module is compiled for the unit tests of this crate, and for the tests
//! of a crate that depends on this one with the `test-utils` feature.

use crate::{
    AccessWidth, AddressSpace, CachePolicy, Condition, Extension, Instruction,
    RoundingMode, Type, Value,
};

/// The field values of a `load` instruction for [`load`].
#[derive(Clone, Copy, Debug)]
pub struct LoadFields {
    /// The address space.
    pub space: AddressSpace,
    /// The access width.
    pub width: AccessWidth,
    /// The cache policy.
    pub cache: CachePolicy,
    /// The guard predicate index.
    pub pred: usize,
    /// Whether the guard predicate is inverted.
    pub pred_inv: bool,
    /// The destination register index.
    pub rd: usize,
    /// The base register index.
    pub base: usize,
    /// The widening extension.
    pub ext: Extension,
    /// The signed byte offset.
    pub offset: i32,
}

/// The field values of a `store` instruction for [`store`].
#[derive(Clone, Copy, Debug)]
pub struct StoreFields {
    /// The address space.
    pub space: AddressSpace,
    /// The access width.
    pub width: AccessWidth,
    /// The cache policy.
    pub cache: CachePolicy,
    /// The guard predicate index.
    pub pred: usize,
    /// Whether the guard predicate is inverted.
    pub pred_inv: bool,
    /// The base register index.
    pub base: usize,
    /// The source register index.
    pub rs: usize,
    /// The signed byte offset.
    pub offset: i32,
}

/// Builds the instruction the ISA calls `name` from its field values.
///
/// # Errors
///
/// Returns an error when the ISA has no instruction called `name`, or when
/// `fields` states no word of it: a field the format lacks, a field that is
/// set twice, a value of the wrong kind, or one the field cannot hold.
pub fn build(
    name: &str,
    fields: &[(&str, Value)],
) -> Result<Instruction, Box<dyn std::error::Error>> {
    let specs: Vec<&'static crate::InstructionSpec> =
        crate::find(name).collect();

    if specs.is_empty() {
        return Err(format!("the ISA lacks {name}").into());
    }

    let spec = specs
        .iter()
        .copied()
        .find(|spec| {
            fields.iter().all(|(field, _)| spec.field(field).is_some())
        })
        .unwrap_or(specs[0]);
    let mut builder = spec.builder();

    for (field, value) in fields {
        builder = builder.set(field, *value)?;
    }

    Ok(builder.build()?)
}

/// Builds the register form of `add`, which reads `rs1` and `rs2`.
///
/// # Errors
///
/// Returns the errors of [`build`].
pub fn add(
    kind: Type,
    rounding: RoundingMode,
    sat: bool,
    rd: usize,
    rs1: usize,
    rs2: usize,
) -> Result<Instruction, Box<dyn std::error::Error>> {
    build(
        "add",
        &[
            ("type", Value::Type(kind)),
            ("rounding", Value::Rounding(rounding)),
            ("sat", Value::Flag(sat)),
            ("rd", Value::Gpr(rd)),
            ("rs1", Value::Gpr(rs1)),
            ("rs2", Value::Gpr(rs2)),
        ],
    )
}

/// Builds the immediate form of `add`, which reads `rs1` and `imm`.
///
/// # Errors
///
/// Returns the errors of [`build`].
pub fn add_imm(
    kind: Type,
    rounding: RoundingMode,
    sat: bool,
    rd: usize,
    rs1: usize,
    imm: u32,
) -> Result<Instruction, Box<dyn std::error::Error>> {
    build(
        "add",
        &[
            ("type", Value::Type(kind)),
            ("rounding", Value::Rounding(rounding)),
            ("sat", Value::Flag(sat)),
            ("rd", Value::Gpr(rd)),
            ("rs1", Value::Gpr(rs1)),
            ("imm", Value::Immediate(imm)),
        ],
    )
}

/// Builds a `load` instruction from `fields`.
///
/// # Errors
///
/// Returns the errors of [`build`].
pub fn load(
    fields: LoadFields,
) -> Result<Instruction, Box<dyn std::error::Error>> {
    build(
        "load",
        &[
            ("space", Value::Space(fields.space)),
            ("width", Value::Width(fields.width)),
            ("cache", Value::Cache(fields.cache)),
            ("pred", Value::Predicate(fields.pred)),
            ("pred_inv", Value::Flag(fields.pred_inv)),
            ("rd", Value::Gpr(fields.rd)),
            ("base", Value::Gpr(fields.base)),
            ("ext", Value::Extension(fields.ext)),
            ("offset", Value::Offset(fields.offset)),
        ],
    )
}

/// Builds a `store` instruction from `fields`.
///
/// # Errors
///
/// Returns the errors of [`build`].
pub fn store(
    fields: StoreFields,
) -> Result<Instruction, Box<dyn std::error::Error>> {
    build(
        "store",
        &[
            ("space", Value::Space(fields.space)),
            ("width", Value::Width(fields.width)),
            ("cache", Value::Cache(fields.cache)),
            ("pred", Value::Predicate(fields.pred)),
            ("pred_inv", Value::Flag(fields.pred_inv)),
            ("base", Value::Gpr(fields.base)),
            ("rs", Value::Gpr(fields.rs)),
            ("offset", Value::Offset(fields.offset)),
        ],
    )
}

/// Builds a `br` instruction with guard predicate `(pred, pred_inv)` and
/// signed instruction-count `offset`.
///
/// # Errors
///
/// Returns the errors of [`build`].
pub fn br(
    pred: usize,
    pred_inv: bool,
    offset: i32,
) -> Result<Instruction, Box<dyn std::error::Error>> {
    build(
        "br",
        &[
            ("pred", Value::Predicate(pred)),
            ("pred_inv", Value::Flag(pred_inv)),
            ("offset", Value::Offset(offset)),
        ],
    )
}

/// Builds an `exit` instruction.
///
/// # Errors
///
/// Returns the errors of [`build`].
pub fn exit() -> Result<Instruction, Box<dyn std::error::Error>> {
    build("exit", &[])
}

/// Builds the register form of `cmp`, which compares `rs1` and `rs2`.
///
/// # Errors
///
/// Returns the errors of [`build`].
pub fn cmp(
    kind: Type,
    cond: Condition,
    pd: usize,
    rs1: usize,
    rs2: usize,
) -> Result<Instruction, Box<dyn std::error::Error>> {
    build(
        "cmp",
        &[
            ("type", Value::Type(kind)),
            ("cond", Value::Condition(cond)),
            ("pd", Value::Predicate(pd)),
            ("rs1", Value::Gpr(rs1)),
            ("rs2", Value::Gpr(rs2)),
        ],
    )
}

/// Builds the immediate form of `cmp`, which compares `rs1` and `imm`.
///
/// # Errors
///
/// Returns the errors of [`build`].
pub fn cmp_imm(
    kind: Type,
    cond: Condition,
    pd: usize,
    rs1: usize,
    imm: u32,
) -> Result<Instruction, Box<dyn std::error::Error>> {
    build(
        "cmp",
        &[
            ("type", Value::Type(kind)),
            ("cond", Value::Condition(cond)),
            ("pd", Value::Predicate(pd)),
            ("rs1", Value::Gpr(rs1)),
            ("imm", Value::Immediate(imm)),
        ],
    )
}
