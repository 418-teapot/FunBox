//! Fixtures and helpers the ISA tests share.

use crate::asm::SourceErrorKind as Kind;
use crate::test_utils::build;
use crate::{
    FieldKind, FieldSpec, FormatSpec, Instruction, InstructionSpec, Operation,
    RoundingMode, Type, Value,
};

/// What a test returns.
pub type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Which operand form of `add` a test fixture builds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AddForm {
    /// The two-register form (`rs1`, `rs2`).
    Register,
    /// The register-immediate form (`rs1`, `imm`).
    Immediate,
}

/// Builds an `add` instruction of `form` with the given type, rounding mode
/// and flag.
pub fn sample(
    form: AddForm,
    kind: Type,
    rounding: RoundingMode,
    sat: bool,
) -> Result<Instruction, Box<dyn std::error::Error>> {
    let operand = match form {
        AddForm::Register => ("rs2", Value::Gpr(42)),
        AddForm::Immediate => ("imm", Value::Immediate(0xdead_beef)),
    };

    build(
        "add",
        &[
            ("type", Value::Type(kind)),
            ("rounding", Value::Rounding(rounding)),
            ("sat", Value::Flag(sat)),
            ("rd", Value::Gpr(63)),
            ("rs1", Value::Gpr(17)),
            operand,
        ],
    )
}

/// Asserts that `source` fails to assemble, with the error at `line` and
/// `column`.
pub fn assert_error(
    source: &str,
    line: usize,
    column: usize,
    kind: &Kind,
) -> TestResult {
    let error = crate::asm::assemble(source).err().ok_or_else(
        || -> Box<dyn std::error::Error> {
            format!("{source:?} assembled").into()
        },
    )?;

    assert_eq!(
        (error.line(), error.column()),
        (line, column),
        "the place of the error of {source:?}: {error}"
    );
    assert_eq!(error.kind(), kind, "the error of {source:?}");

    Ok(())
}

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
    assembly: "{name} {pd}, {rs1}",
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
    operation: Operation::Add,
    format: &PREDICATED,
    opcode: 0x7d,
};
