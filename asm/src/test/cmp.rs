use isa::{Condition, Instruction, PREDICATE_TRUE, Type, Value};

use super::{TestResult, assert_error};
use crate::{SourceErrorKind as Kind, assemble, disassemble, text};

#[test]
fn documented_cmps_round_trip() -> TestResult {
    let cases = [
        ("p0 = cmp.eq r1, r2 : u64", 0x0280_4001_0800_0000_u64),
        (
            "p3 = cmp.lt r5, 0xdeadbeef : s32",
            0x030d_00c5_dead_beef_u64,
        ),
        ("pt = cmp.true r63, r62 : f32", 0x02a3_c1ff_f800_0000_u64),
        (
            "p6 = cmp.uno r0, 0x000000ff : f8e8m0fnu",
            0x0332_0180_0000_00ff_u64,
        ),
    ];

    for (src, word) in cases {
        let instructions = assemble(src)?;
        assert_eq!(instructions.len(), 1);
        assert_eq!(instructions[0].word(), word, "word of {src:?}");
        assert_eq!(text(&instructions[0]), src);
        assert_eq!(disassemble(&instructions), format!("{src}\n"));
    }

    Ok(())
}

#[test]
fn integer_and_float_cmp_types_and_conditions_round_trip() -> TestResult {
    let other_int_types = [
        Type::S64,
        Type::U32,
        Type::S32,
        Type::U16,
        Type::S16,
        Type::U8,
        Type::S8,
    ];
    let int_conds = [
        (Condition::Oeq, "eq"),
        (Condition::One, "ne"),
        (Condition::Olt, "lt"),
        (Condition::Ole, "le"),
        (Condition::Ogt, "gt"),
        (Condition::Oge, "ge"),
    ];

    let assert_cmp_round_trip =
        |ty: Type, cond: Condition, name: &str| -> TestResult {
            let reg_text = format!("p1 = cmp.{name} r2, r3 : {}", ty.name());
            let reg_inst = assemble(&reg_text)?;
            assert_eq!(reg_inst[0].condition_of("cond"), Some(cond));
            assert_eq!(text(&reg_inst[0]), reg_text);

            let imm_text =
                format!("p2 = cmp.{name} r4, 0x00000007 : {}", ty.name());
            let imm_inst = assemble(&imm_text)?;
            assert_eq!(imm_inst[0].condition_of("cond"), Some(cond));
            assert_eq!(text(&imm_inst[0]), imm_text);
            Ok(())
        };

    for (cond, name) in int_conds {
        assert_cmp_round_trip(Type::U64, cond, name)?;
    }
    for ty in other_int_types {
        assert_cmp_round_trip(ty, Condition::Olt, "lt")?;
    }

    for cond in Condition::ALL.iter().copied() {
        assert_cmp_round_trip(Type::F32, cond, cond.float_name())?;
    }
    for ty in Type::ALL
        .iter()
        .copied()
        .filter(|ty| ty.is_float() && *ty != Type::F32)
    {
        assert_cmp_round_trip(ty, Condition::Uno, Condition::Uno.float_name())?;
    }

    Ok(())
}

#[test]
fn cmp_cross_validation_errors_report_exact_column() -> TestResult {
    let cases = [
        (
            "p0 = cmp.oeq r1, r2 : u64",
            10,
            Kind::UnsupportedCondition("oeq".to_owned()),
        ),
        (
            "p0 = cmp.uno r1, 0x1 : s8",
            10,
            Kind::UnsupportedCondition("uno".to_owned()),
        ),
        (
            "p0 = cmp.eq r1, r2 : f32",
            10,
            Kind::UnsupportedCondition("eq".to_owned()),
        ),
        (
            "p0 = cmp.lt r1, 0x3f800000 : f8e8m0fnu",
            10,
            Kind::UnsupportedCondition("lt".to_owned()),
        ),
        (
            "p0 = cmp.eq r1, r2 : bool",
            22,
            Kind::UnsupportedType("bool".to_owned()),
        ),
        (
            "p0 = cmp.oeq r1, 0x1 : bool",
            24,
            Kind::UnsupportedType("bool".to_owned()),
        ),
        (
            "p0 = cmp.bogus r1, r2 : u64",
            10,
            Kind::UnknownCondition("bogus".to_owned()),
        ),
        (
            "p0 = cmp. r1, r2 : u64",
            10,
            Kind::Expected("a modifier".to_owned()),
        ),
        (
            "p0 = cmp r1, r2 : u64",
            9,
            Kind::Expected("\".\"".to_owned()),
        ),
        (
            "p0 = cmp.eq.ne r1, r2 : u64",
            12,
            Kind::DuplicateModifier(".ne".to_owned()),
        ),
        (
            "@p1 p0 = cmp.eq r1, r2 : u64",
            1,
            Kind::UnexpectedPredicate("cmp".to_owned()),
        ),
        (
            "p0 = cmp.eq r1, 0x10 : u128",
            24,
            Kind::UnknownType("u128".to_owned()),
        ),
    ];

    for (source, column, kind) in cases {
        assert_error(source, 1, column, &kind)?;
    }

    Ok(())
}

#[test]
fn raw_invalid_int_condition_or_bool_disassembles_without_panic() -> TestResult
{
    let spec = isa::find("cmp").next().ok_or("missing cmp spec")?;

    for (ty, cond, expected) in [
        (Type::U64, Condition::False, "p0 = cmp.false r1, r2 : u64"),
        (Type::S32, Condition::Uno, "p0 = cmp.uno r1, r2 : s32"),
        (Type::U8, Condition::True, "p0 = cmp.true r1, r2 : u8"),
        (Type::Bool, Condition::Oeq, "p0 = cmp.oeq r1, r2 : bool"),
    ] {
        let word = spec
            .builder()
            .set("type", Value::Type(ty))?
            .set("cond", Value::Condition(cond))?
            .set("pd", Value::Predicate(0))?
            .set("rs1", Value::Gpr(1))?
            .set("rs2", Value::Gpr(2))?
            .build()?
            .word();

        let decoded: Instruction = isa::decode(word)?;
        assert_eq!(text(&decoded), expected);
    }

    let pt_word = spec
        .builder()
        .set("type", Value::Type(Type::U64))?
        .set("cond", Value::Condition(Condition::Oeq))?
        .set("pd", Value::Predicate(PREDICATE_TRUE))?
        .set("rs1", Value::Gpr(1))?
        .set("rs2", Value::Gpr(2))?
        .build()?
        .word();
    assert_eq!(text(&isa::decode(pt_word)?), "pt = cmp.eq r1, r2 : u64");

    Ok(())
}
