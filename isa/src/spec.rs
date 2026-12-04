//! The instructions of the core and their static definitions.

use crate::format::{FieldKind, FieldSpec, FormatSpec};

/// The operation an instruction performs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operation {
    /// Add two typed register operands.
    Add,
    /// Add a typed register operand and an immediate.
    Addi,
}

/// The static definition of one instruction.
#[derive(Debug)]
pub struct InstructionSpec {
    /// The mnemonic of the instruction.
    pub name: &'static str,
    /// The operation the instruction performs.
    pub operation: Operation,
    /// The format that states the layout of the instruction.
    pub format: &'static FormatSpec,
    /// The value the opcode field of the format carries.
    pub opcode: u64,
}

impl InstructionSpec {
    /// The bits every word of the instruction carries as [`Self::pattern`]
    /// states; reserved bits stay out, so any value decodes there.
    #[must_use]
    pub const fn mask(&self) -> u64 {
        let fields = self.format.fields;
        let mut mask = 0;
        let mut index = 0;

        while index < fields.len() {
            if matches!(fields[index].kind, FieldKind::Opcode) {
                mask |= fields[index].mask();
            }
            index += 1;
        }

        mask
    }

    /// The bits every word of the instruction carries, which identify it among
    /// the instructions of the ISA.
    #[must_use]
    pub const fn pattern(&self) -> u64 {
        let fields = self.format.fields;
        let mut index = 0;

        while index < fields.len() {
            if matches!(fields[index].kind, FieldKind::Opcode) {
                return self.opcode << fields[index].lsb;
            }
            index += 1;
        }

        0
    }

    /// The field of the format called `name`, if the format has one.
    #[must_use]
    pub fn field(&self, name: &str) -> Option<&'static FieldSpec> {
        let fields: &'static [FieldSpec] = self.format.fields;

        fields.iter().find(|field| field.name == name)
    }

    /// The builder of a word for the instruction, holding its fixed bits.
    #[must_use]
    pub const fn builder(&'static self) -> crate::WordBuilder {
        crate::WordBuilder::new(self)
    }
}

/// The spec of the field called `name`, which spans the bits `msb..=lsb`.
const fn field(
    name: &'static str,
    msb: u32,
    lsb: u32,
    kind: FieldKind,
) -> FieldSpec {
    FieldSpec {
        name,
        msb,
        lsb,
        kind,
    }
}

/// The two-register format: `rd` receives the sum of `rs1` and `rs2`.
static FORMAT_RR: FormatSpec = FormatSpec {
    assembly: "{name}.gpr.{type}{rounding}{sat} {rd}, {rs1}, {rs2}",
    fields: &[
        field("opcode", 63, 55, FieldKind::Opcode),
        field("type", 54, 50, FieldKind::Type),
        field("rounding", 49, 47, FieldKind::Rounding),
        field("sat", 46, 46, FieldKind::Bool),
        field("reserved0", 45, 44, FieldKind::Reserved),
        field("rd", 43, 38, FieldKind::Register),
        field("rs1", 37, 32, FieldKind::Register),
        field("rs2", 31, 26, FieldKind::Register),
        field("reserved1", 25, 0, FieldKind::Reserved),
    ],
};

/// The register-immediate format: `rd` receives the sum of `rs1` and `imm`.
static FORMAT_RI: FormatSpec = FormatSpec {
    assembly: "{name}.gpr.{type}{rounding}{sat} {rd}, {rs1}, {imm}",
    fields: &[
        field("opcode", 63, 55, FieldKind::Opcode),
        field("type", 54, 50, FieldKind::Type),
        field("rounding", 49, 47, FieldKind::Rounding),
        field("sat", 46, 46, FieldKind::Bool),
        field("reserved0", 45, 44, FieldKind::Reserved),
        field("rd", 43, 38, FieldKind::Register),
        field("rs1", 37, 32, FieldKind::Register),
        field("imm", 31, 0, FieldKind::Immediate),
    ],
};

/// The `add` instruction, in the two-register format.
pub static ADD: InstructionSpec = InstructionSpec {
    name: "add",
    operation: Operation::Add,
    format: &FORMAT_RR,
    opcode: 0x01,
};

/// The `addi` instruction, in the register-immediate format.
pub static ADDI: InstructionSpec = InstructionSpec {
    name: "addi",
    operation: Operation::Addi,
    format: &FORMAT_RI,
    opcode: 0x02,
};

/// Every instruction the core implements.
pub static INSTRUCTIONS: &[&InstructionSpec] = &[&ADD, &ADDI];

/// The instruction the ISA calls `name`, if it has one.
#[must_use]
pub fn find(name: &str) -> Option<&'static InstructionSpec> {
    INSTRUCTIONS.iter().copied().find(|spec| spec.name == name)
}
