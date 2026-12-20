//! Fixtures and helpers the ISA tests share.

use crate::{
    Category, FieldKind, FieldSpec, FormatSpec, InstructionSpec, Opcode,
    Operation, SlotSpec, SyntaxSpec,
};

/// What a test returns.
pub type TestResult = Result<(), Box<dyn std::error::Error>>;

/// The unique instruction the ISA must define under `name`.
pub fn spec(
    name: &str,
) -> Result<&'static InstructionSpec, Box<dyn std::error::Error>> {
    let mut found = crate::find(name);
    let first = found.next().ok_or_else(|| -> Box<dyn std::error::Error> {
        format!("the ISA lacks {name}").into()
    })?;

    if found.next().is_some() {
        return Err(
            format!("the ISA defines multiple {name} instructions").into()
        );
    }

    Ok(first)
}

/// A test format with a three-bit predicate and a general-purpose register,
/// which exercises the predicate operands the ISA defines but no instruction
/// carries yet: `predicated {pd}, {rs1}`.
pub static PREDICATED: FormatSpec = FormatSpec {
    name: "Predicated",
    syntax: SyntaxSpec {
        guard: None,
        lhs: &[],
        modifiers: &[],
        operands: &[SlotSpec::Field("pd"), SlotSpec::Field("rs1")],
        suffix: None,
    },
    fields: &[
        FieldSpec {
            name: "opcode",
            msb: 63,
            lsb: 56,
            kind: FieldKind::Opcode,
        },
        FieldSpec {
            name: "pd",
            msb: 55,
            lsb: 53,
            kind: FieldKind::Predicate,
        },
        FieldSpec {
            name: "rs1",
            msb: 52,
            lsb: 47,
            kind: FieldKind::Gpr,
        },
        FieldSpec {
            name: "reserved",
            msb: 46,
            lsb: 0,
            kind: FieldKind::Reserved,
        },
    ],
    elements: &[],
};

/// The instruction the tests of the predicate operands assemble, whose format
/// is [`PREDICATED`].
pub static PREDICATED_OP: InstructionSpec = InstructionSpec {
    id: "Predicated",
    name: "predicated",
    summary: "Synthetic predicate-operand instruction for encoding tests.",
    category: Category::Comparison,
    operation: Operation::Add,
    format: &PREDICATED,
    opcode: Opcode::scalar(Category::Comparison, 0x1d),
};
