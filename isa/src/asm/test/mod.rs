mod cmp;
mod control;
mod load;
mod store;
mod template;

use crate::asm::{self, SourceErrorKind as Kind};
use crate::test::{AddForm, TestResult, assert_error, sample};
use crate::{FieldKind, Instruction, RoundingMode, Type};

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
    // The canonical text, then the word of the documented layout.
    let cases = [
        ("r1 = add r2, r3 : u64", 0x0080_0042_0c00_0000_u64),
        ("r1 = add r2, 0xdeadbeef : u64", 0x0100_0042_dead_beef),
        ("r1 = add r2, 0xffffffff : u64", 0x0100_0042_ffff_ffff),
        ("r5 = add.rne.sat r6, r7 : f32", 0x00a0_c146_1c00_0000),
        ("r63 = add.rtz r62, 0xffffffff : s32", 0x010d_0ffe_ffff_ffff),
        (
            "r0 = add.rup.sat r1, 0x80000000 : u8",
            0x011a_4001_8000_0000,
        ),
    ];

    for (text, word) in cases {
        let instructions = asm::assemble(text)?;

        assert_eq!(
            instructions.len(),
            1,
            "{text:?} assembled to {} instructions",
            instructions.len()
        );
        assert_eq!(instructions[0].word(), word, "the word of {text:?}");
        assert_eq!(asm::text(&instructions[0]), text, "the text of {text:?}");
        assert_eq!(
            asm::disassemble(&instructions),
            format!("{text}\n"),
            "the text of the list holding {text:?}"
        );
    }

    Ok(())
}

#[test]
fn comments_blank_lines_and_blanks_stay_out_of_the_way() -> TestResult {
    let source = "\
# A whole line of comment, at the start of the file.
\tr1 = add   r2 ,\tr3   : u64   # and a comment after the operands

  r0=add.rup.sat r1,0x7f:u8
  @p0   r1 = load.cg   global[r2+4] : s32
  generic[r2]=store.wt r1:u64
# A last comment, with the file ending after it.
";

    let instructions = asm::assemble(source)?;

    assert_eq!(
        asm::disassemble(&instructions),
        "\
r1 = add r2, r3 : u64
r0 = add.rup.sat r1, 0x0000007f : u8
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
        let decoded = crate::decode(all_reserved_bits(&instruction))?;

        assert_ne!(
            decoded.word(),
            instruction.word(),
            "{form:?} add carries no reserved bits"
        );

        let text = asm::text(&decoded);
        let assembled = asm::assemble(&text)?;

        assert_eq!(
            assembled[0].word(),
            instruction.word(),
            "the text {text:?} of {form:?} add with its reserved bits set"
        );
    }

    Ok(())
}

#[test]
fn the_mnemonic_errors_state_the_line_and_the_column() -> TestResult {
    // Source, line, column, and what is wrong with it.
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
        (
            "r1 = add.sat.rne r2, r3 : u64",
            1,
            13,
            Kind::UnknownModifier(".rne".to_owned()),
        ),
        (
            "r1 = add r2, r3 u64",
            1,
            17,
            Kind::Expected("\":\"".to_owned()),
        ),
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
