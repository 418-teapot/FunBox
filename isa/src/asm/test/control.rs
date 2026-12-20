use crate::asm::{self, SourceErrorKind as Kind};
use crate::test::{TestResult, assert_error};
use crate::test_utils::{add_imm, br, exit};
use crate::{PREDICATE_TRUE, RoundingMode, Type};

#[test]
fn exit_assembles_and_disassembles() -> TestResult {
    let insts = asm::assemble("exit\n")?;
    assert_eq!(insts.len(), 1);
    assert_eq!(insts[0].word(), 0x0400_0000_0000_0000);
    assert_eq!(asm::text(&insts[0]), "exit");
    assert_eq!(asm::disassemble(&insts), "exit\n");
    Ok(())
}

#[test]
fn exit_rejects_predicates_modifiers_and_operands() -> TestResult {
    let cases = [
        (
            "@p0 exit",
            1,
            1,
            Kind::UnexpectedPredicate("exit".to_owned()),
        ),
        (
            "@!p0 exit",
            1,
            1,
            Kind::UnexpectedPredicate("exit".to_owned()),
        ),
        ("exit 1", 1, 6, Kind::TrailingText("1".to_owned())),
        ("exit.sat", 1, 5, Kind::UnknownModifier(".sat".to_owned())),
    ];
    for (source, line, col, kind) in cases {
        assert_error(source, line, col, &kind)?;
    }
    Ok(())
}

#[test]
fn br_text_formats_signed_instruction_offsets_and_predicates() -> TestResult {
    let cases = [
        (br(PREDICATE_TRUE, false, 4)?, "br +4"),
        (br(0, false, -2)?, "@p0 br -2"),
        (br(0, true, 0)?, "@!p0 br 0"),
        (br(PREDICATE_TRUE, true, 1)?, "@!pt br +1"),
        (br(6, true, -8_388_608)?, "@!p6 br -8388608"),
        (br(1, false, 8_388_607)?, "@p1 br +8388607"),
    ];
    for (inst, expected) in cases {
        assert_eq!(asm::text(&inst), expected);
    }
    Ok(())
}

#[test]
fn two_pass_assembler_resolves_forward_backward_self_and_aliased_labels()
-> TestResult {
    let source = "\
# Entry
    r1 = add r0, 0x0 : u64
^loop:   # loop start
^alias:
    r1 = add r1, 0x1 : u64
    p0 = cmp.lt r1, 0x3 : u64
    @p0 br ^loop
    @!pt br ^alias
    br ^done
    r2 = add r0, 0x99 : u64
^done:
    exit
";
    let insts = asm::assemble(source)?;
    assert_eq!(insts.len(), 8);
    assert_eq!(insts[3].offset_of("offset"), Some(-2));
    assert_eq!(insts[3].predicate_of("pred"), Some(0));
    assert_eq!(insts[3].flag_of("pred_inv"), Some(false));
    assert_eq!(insts[4].offset_of("offset"), Some(-3));
    assert_eq!(insts[4].predicate_of("pred"), Some(PREDICATE_TRUE));
    assert_eq!(insts[4].flag_of("pred_inv"), Some(true));
    assert_eq!(insts[5].offset_of("offset"), Some(2));
    assert_eq!(asm::text(&insts[3]), "@p0 br -2");
    assert_eq!(asm::text(&insts[4]), "@!pt br -3");
    assert_eq!(asm::text(&insts[5]), "br +2");
    assert_eq!(asm::text(&insts[7]), "exit");

    let self_loop = asm::assemble("^spin:\n  @!p1 br ^spin\n")?;
    assert_eq!(self_loop.len(), 1);
    assert_eq!(self_loop[0].offset_of("offset"), Some(0));
    assert_eq!(asm::text(&self_loop[0]), "@!p1 br 0");

    Ok(())
}

#[test]
fn disassemble_emits_bb_labels_in_ascending_order_and_round_trips() -> TestResult
{
    let insts = vec![
        add_imm(Type::U64, RoundingMode::None, false, 1, 0, 0)?,
        br(PREDICATE_TRUE, false, 2)?, // target 3
        add_imm(Type::U64, RoundingMode::None, false, 2, 0, 1)?,
        br(0, true, -2)?,  // target 1
        br(0, false, -1)?, // target 3
        exit()?,
    ];
    let text = asm::disassemble(&insts);
    assert_eq!(
        text,
        "\
r1 = add r0, 0x00000000 : u64
^bb0:
br ^bb1
r2 = add r0, 0x00000001 : u64
^bb1:
@!p0 br ^bb0
@p0 br ^bb1
exit
"
    );

    let reassembled = asm::assemble(&text)?;
    let orig_words: Vec<u64> =
        insts.iter().map(crate::Instruction::word).collect();
    let re_words: Vec<u64> =
        reassembled.iter().map(crate::Instruction::word).collect();
    assert_eq!(re_words, orig_words);
    Ok(())
}

#[test]
fn disassemble_falls_back_for_out_of_range_branch_targets() -> TestResult {
    let insts = vec![
        br(PREDICATE_TRUE, false, -1)?,
        br(0, true, 5)?,
        br(1, false, 0)?,
    ];
    let text = asm::disassemble(&insts);
    assert_eq!(
        text,
        "\
br -1
@!p0 br +5
^bb0:
@p1 br ^bb0
"
    );
    Ok(())
}

#[test]
fn label_and_branch_errors_report_exact_line_and_column() -> TestResult {
    let cases = [
        (
            "^loop: r1 = add r0, 1 : u64",
            1,
            8,
            Kind::LabelNotStandalone("r1 = add r0, 1 : u64".to_owned()),
        ),
        (
            "  ^a: ^b:",
            1,
            7,
            Kind::LabelNotStandalone("^b:".to_owned()),
        ),
        (
            "^dup:\nexit\n^dup:\nexit",
            3,
            1,
            Kind::DuplicateLabel("dup".to_owned()),
        ),
        (
            "exit\n  ^dangling:",
            2,
            3,
            Kind::DanglingLabel("dangling".to_owned()),
        ),
        (
            "  @p0 br ^missing",
            1,
            10,
            Kind::UndefinedLabel("missing".to_owned()),
        ),
        ("br -2", 1, 4, Kind::InvalidLabel("-2".to_owned())),
        ("br ^1bad", 1, 4, Kind::InvalidLabel("^1bad".to_owned())),
        ("^1bad:\nexit", 1, 1, Kind::InvalidLabel("^1bad".to_owned())),
        ("^no_colon\nexit", 1, 10, Kind::Expected("\":\"".to_owned())),
        ("br", 1, 3, Kind::MissingOperand),
        (
            "br.sat ^a\n^a:\nexit",
            1,
            3,
            Kind::UnknownModifier(".sat".to_owned()),
        ),
        (
            "br ^a extra\n^a:\nexit",
            1,
            7,
            Kind::TrailingText("extra".to_owned()),
        ),
    ];

    for (source, line, col, kind) in cases {
        assert_error(source, line, col, &kind)?;
    }
    Ok(())
}
