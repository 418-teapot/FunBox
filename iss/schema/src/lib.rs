//! Typed schema of the ISA table.
//!
//! This crate states, as plain data, the shape the table has to write; reading,
//! expanding and checking it belong to the simulator that consumes these types.

use std::collections::BTreeMap;

use serde::Deserialize;

/// The table as written, before an instruction binds its opcode.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    /// The `[type]` table: the operand types a format may name.
    #[serde(rename = "type")]
    pub types: BTreeMap<String, TypeInfo>,
    /// The `[rounding]` table: the code the rounding field stores.
    pub rounding: BTreeMap<String, u64>,
    /// The `[format]` table: the fields of each instruction format.
    pub format: BTreeMap<String, Format>,
    /// The `[[instruction]]` table.
    pub instruction: Vec<Entry>,
}

/// One layout of the `[format]` table.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Format {
    /// The mnemonic template; it documents the format and is not assembled.
    pub assembly: String,
    /// The fields of the format, by name.
    pub fields: BTreeMap<String, Slot>,
}

/// One field of a format, before an instruction binds the opcode.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    /// What the field carries.
    pub kind: Label,
    /// Most significant and least significant bit of the field.
    pub bits: [u32; 2],
    /// Direction of the operand the field carries, when it carries one.
    pub role: Option<FieldRole>,
}

/// What the `kind` of a field names.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Label {
    /// The bits that identify the instruction.
    Opcode,
    /// An operand type, coded by the `[type]` table.
    Type,
    /// A rounding mode, coded by the `[rounding]` table.
    Rounding,
    /// A one-bit flag.
    Bool,
    /// Bits that carry neither identity nor an operand.
    Reserved,
    /// The number of a register.
    Register,
    /// An immediate value.
    Immediate,
}

/// Direction of the operand a field carries.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum FieldRole {
    /// The instruction reads the operand.
    Input,
    /// The instruction writes the operand.
    Output,
}

/// One entry of the `[[instruction]]` table.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// The mnemonic of the instruction.
    pub name: String,
    /// The name of the format that states the field layout.
    pub format: String,
    /// The value the opcode field carries.
    pub opcode: u64,
    /// The operation the instruction performs.
    pub operation: Operation,
    /// The prose the table states about the instruction.
    pub behavior: Behavior,
}

/// The operation an instruction performs.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Operation {
    /// Add two operands.
    Add,
    /// Add a register operand and an immediate.
    Addi,
}

/// The prose the table states about an instruction.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Behavior {
    /// What the instruction does, in one sentence.
    pub summary: String,
    /// Formula of the instruction, kept as written and never evaluated.
    pub pseudocode: String,
}

/// What the values of a type denote.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum TypeClass {
    /// A two's complement integer.
    Integer,
    /// An IEEE 754 or OCP floating-point value.
    Float,
    /// A one-bit truth value, which has no arithmetic.
    Bool,
}

/// One type of the `[type]` table, beyond the code a format stores.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TypeInfo {
    /// Value the type field stores for this type.
    pub code: u64,
    /// What the values of the type denote.
    pub class: TypeClass,
    /// Width of the value in bits, which the encoding does not carry.
    pub width: u32,
    /// Whether the type is a signed integer, or `None` for a type of any
    /// other class: neither a float nor a `bool` has a sign of its own.
    pub signed: Option<bool>,
}
