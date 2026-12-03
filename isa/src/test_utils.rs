//! Instruction builders the tests of the ISA and of the simulator share.
//!
//! The module is compiled for the unit tests of this crate, and for the tests
//! of a crate that depends on this one with the `test-utils` feature.

use crate::{Instruction, RoundingMode, Type, Value};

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
    let spec =
        crate::find(name).ok_or_else(|| -> Box<dyn std::error::Error> {
            format!("the ISA lacks {name}").into()
        })?;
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
            ("rd", Value::Register(rd)),
            ("rs1", Value::Register(rs1)),
            ("rs2", Value::Register(rs2)),
        ],
    )
}

/// Builds the immediate form of `addi`, which reads `rs1` and `imm`.
///
/// # Errors
///
/// Returns the errors of [`build`].
pub fn addi(
    kind: Type,
    rounding: RoundingMode,
    sat: bool,
    rd: usize,
    rs1: usize,
    imm: u32,
) -> Result<Instruction, Box<dyn std::error::Error>> {
    build(
        "addi",
        &[
            ("type", Value::Type(kind)),
            ("rounding", Value::Rounding(rounding)),
            ("sat", Value::Flag(sat)),
            ("rd", Value::Register(rd)),
            ("rs1", Value::Register(rs1)),
            ("imm", Value::Immediate(imm)),
        ],
    )
}
