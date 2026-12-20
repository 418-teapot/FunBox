//! Unit tests for the `asm` crate.

mod add;
mod cmp;
mod control;
mod load;
mod parser;
mod sema;
mod store;
mod verify;

use isa::test_utils::build;
use isa::{FieldKind, Instruction, RoundingMode, Type, Value};

use crate::{SourceErrorKind as Kind, assemble, disassemble, text};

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
    let error = assemble(source).err().ok_or_else(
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

fn all_reserved_bits(instruction: &Instruction) -> u64 {
    let mut word = instruction.word();

    for field in instruction.spec().format.fields {
        if matches!(field.kind, FieldKind::Reserved) {
            word |= field.mask();
        }
    }

    word
}

#[test]
fn the_tools_round_trip_the_documented_words() -> TestResult {
    let cases = [
        ("r1 = add r2, r3 : u64", 0x1000_0042_0c00_0000_u64),
        ("r1 = add r2, 0xdeadbeef : u64", 0x1080_0042_dead_beef),
        ("r1 = add r2, 0xffffffff : u64", 0x1080_0042_ffff_ffff),
        ("r5 = add.rne.sat r6, r7 : f32", 0x1020_c146_1c00_0000),
        ("r63 = add r62, 0xffffffff : s32", 0x108c_0ffe_ffff_ffff),
        ("r0 = add.sat r1, 0x80000000 : u8", 0x1098_4001_8000_0000),
        ("r63 = add.rtz r62, 0xffffffff : f16", 0x10a9_0ffe_ffff_ffff),
        (
            "r0 = add.rup.sat r1, 0x80000000 : f32",
            0x10a2_4001_8000_0000,
        ),
    ];

    for (src, word) in cases {
        let instructions = assemble(src)?;

        assert_eq!(
            instructions.len(),
            1,
            "{src:?} assembled to {} instructions",
            instructions.len()
        );
        assert_eq!(instructions[0].word(), word, "the word of {src:?}");
        assert_eq!(text(&instructions[0]), src, "the text of {src:?}");
        assert_eq!(
            disassemble(&instructions),
            format!("{src}\n"),
            "the text of the list holding {src:?}"
        );
    }

    Ok(())
}

#[test]
fn comments_blank_lines_and_blanks_stay_out_of_the_way() -> TestResult {
    let source = "\
# A whole line of comment, at the start of the file.
\tr1 = add   r2 ,\tr3   : u64   # and a comment after the operands

  r0=add.rup.sat r1,0x7f:f16
  @p0   r1 = load.cg   global[ r2 + 4 ] : s32
  generic[r2]=store.wt r1:u64
# A last comment, with the file ending after it.
";

    let instructions = assemble(source)?;

    assert_eq!(
        disassemble(&instructions),
        "\
r1 = add r2, r3 : u64
r0 = add.rup.sat r1, 0x0000007f : f16
@p0 r1 = load.cg global[r2+4] : s32
generic[r2] = store.wt r1 : u64
"
    );

    Ok(())
}

#[test]
fn reserved_bits_come_back_zero() -> TestResult {
    for form in [AddForm::Register, AddForm::Immediate] {
        let instruction = sample(form, Type::F32, RoundingMode::Rne, true)?;
        let decoded = isa::decode(all_reserved_bits(&instruction))?;

        assert_ne!(
            decoded.word(),
            instruction.word(),
            "{form:?} add carries no reserved bits"
        );

        let canonical = text(&decoded);
        let assembled = assemble(&canonical)?;

        assert_eq!(
            assembled[0].word(),
            instruction.word(),
            "the text {canonical:?} of {form:?} add with its reserved bits set"
        );
    }

    Ok(())
}

#[test]
fn the_mnemonic_errors_state_the_line_and_the_column() -> TestResult {
    let cases = [
        (
            "r1 = xr r2, r3 : u64",
            1,
            6,
            Kind::UnknownInstruction("xr".to_owned()),
        ),
        (
            "xr r1, r2, r3",
            1,
            1,
            Kind::UnknownInstruction("xr".to_owned()),
        ),
        (
            "r1 = add r2, r3 : u128",
            1,
            19,
            Kind::UnknownType("u128".to_owned()),
        ),
        (
            "r1 = add.none r2, r3 : u64",
            1,
            9,
            Kind::UnknownModifier(".none".to_owned()),
        ),
        (
            "r1 = add.false r2, r3 : u64",
            1,
            9,
            Kind::UnknownModifier(".false".to_owned()),
        ),
        ("r1 = add r2, r3 u64", 1, 17, Kind::MissingComma),
        (
            "r1 = add r2, r3 : ",
            1,
            19,
            Kind::Expected("a type name".to_owned()),
        ),
        (
            "= add r2, r3 : u64",
            1,
            1,
            Kind::InvalidRegister(String::new()),
        ),
        (
            "r1 = ",
            1,
            6,
            Kind::Expected("an instruction name".to_owned()),
        ),
        (
            "r1 = add r2, 0x10",
            1,
            18,
            Kind::Expected("\":\"".to_owned()),
        ),
    ];

    for (source, line, column, kind) in cases {
        assert_error(source, line, column, &kind)?;
    }

    Ok(())
}
