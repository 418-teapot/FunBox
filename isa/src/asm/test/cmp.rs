use crate::asm::{self, SourceErrorKind as Kind};
use crate::test::{TestResult, assert_error};
use crate::{Condition, Instruction, PREDICATE_TRUE, Type, Value};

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

    for (text, word) in cases {
        let instructions = asm::assemble(text)?;
        assert_eq!(instructions.len(), 1);
        assert_eq!(instructions[0].word(), word, "word of {text:?}");
        assert_eq!(asm::text(&instructions[0]), text);
        assert_eq!(asm::disassemble(&instructions), format!("{text}\n"));
    }

    Ok(())
}

#[test]
fn all_valid_integer_and_float_cmp_combinations_round_trip() -> TestResult {
    let int_types = [
        Type::U64,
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

    for ty in int_types {
        for (cond, name) in int_conds {
            let reg_text = format!("p1 = cmp.{name} r2, r3 : {}", ty.name());
            let reg_inst = asm::assemble(&reg_text)?;
            assert_eq!(reg_inst[0].condition_of("cond"), Some(cond));
            assert_eq!(asm::text(&reg_inst[0]), reg_text);

            let imm_text =
                format!("p2 = cmp.{name} r4, 0x00000007 : {}", ty.name());
            let imm_inst = asm::assemble(&imm_text)?;
            assert_eq!(imm_inst[0].condition_of("cond"), Some(cond));
            assert_eq!(asm::text(&imm_inst[0]), imm_text);
        }
    }

    let float_types = Type::ALL.iter().copied().filter(|ty| ty.is_float());
    for ty in float_types {
        for cond in Condition::ALL.iter().copied() {
            let name = cond.float_name();
            let reg_text = format!("p0 = cmp.{name} r1, r2 : {}", ty.name());
            let reg_inst = asm::assemble(&reg_text)?;
            assert_eq!(reg_inst[0].condition_of("cond"), Some(cond));
            assert_eq!(asm::text(&reg_inst[0]), reg_text);

            let imm_text =
                format!("pt = cmp.{name} r3, 0x00000001 : {}", ty.name());
            let imm_inst = asm::assemble(&imm_text)?;
            assert_eq!(imm_inst[0].condition_of("cond"), Some(cond));
            assert_eq!(asm::text(&imm_inst[0]), imm_text);
        }
    }

    Ok(())
}

#[test]
fn cmp_cross_validation_errors_report_exact_column() -> TestResult {
    let cases = [
        // Float-only / prefixed conditions rejected on integer types at {cond} column.
        (
            "p0 = cmp.oeq r1, r2 : u64",
            10,
            Kind::UnsupportedCondition("oeq".to_owned()),
        ),
        (
            "p0 = cmp.oeq r1, 0x10 : u64",
            10,
            Kind::UnsupportedCondition("oeq".to_owned()),
        ),
        (
            "p0 = cmp.une r1, -1 : s32",
            10,
            Kind::UnsupportedCondition("une".to_owned()),
        ),
        (
            "p0 = cmp.ord r1, r2 : u8",
            10,
            Kind::UnsupportedCondition("ord".to_owned()),
        ),
        (
            "p0 = cmp.uno r1, 0x1 : s8",
            10,
            Kind::UnsupportedCondition("uno".to_owned()),
        ),
        (
            "p0 = cmp.false r1, r2 : s64",
            10,
            Kind::UnsupportedCondition("false".to_owned()),
        ),
        (
            "p0 = cmp.true r1, 0x0 : u16",
            10,
            Kind::UnsupportedCondition("true".to_owned()),
        ),
        // Unprefixed integer condition names rejected on float types at {cond} column.
        (
            "p0 = cmp.eq r1, r2 : f32",
            10,
            Kind::UnsupportedCondition("eq".to_owned()),
        ),
        (
            "p0 = cmp.lt r1, 0x3f800000 : f32",
            10,
            Kind::UnsupportedCondition("lt".to_owned()),
        ),
        (
            "p0 = cmp.ne r1, r2 : f8e8m0fnu",
            10,
            Kind::UnsupportedCondition("ne".to_owned()),
        ),
        (
            "p0 = cmp.ge r1, 0x1 : f4e2m1fn",
            10,
            Kind::UnsupportedCondition("ge".to_owned()),
        ),
        // Type::Bool rejected at `: {type}` column.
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
        // Unknown condition name rejected at {cond} column.
        (
            "p0 = cmp.bogus r1, r2 : u64",
            10,
            Kind::UnknownCondition("bogus".to_owned()),
        ),
        (
            "p0 = cmp. r1, r2 : u64",
            10,
            Kind::Expected("a condition".to_owned()),
        ),
        // Missing `.cond`.
        (
            "p0 = cmp r1, r2 : u64",
            9,
            Kind::Expected("\".\"".to_owned()),
        ),
        // Leading predicate rejected.
        (
            "@p1 p0 = cmp.eq r1, r2 : u64",
            1,
            Kind::UnexpectedPredicate("cmp".to_owned()),
        ),
        // Unknown type rejected at type column.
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
    let spec = crate::find("cmp").next().ok_or("missing cmp spec")?;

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

        let decoded: Instruction = crate::decode(word)?;
        assert_eq!(asm::text(&decoded), expected);
    }

    // Verify `pt` is formatted as `pt` in lhs as well.
    let pt_word = spec
        .builder()
        .set("type", Value::Type(Type::U64))?
        .set("cond", Value::Condition(Condition::Oeq))?
        .set("pd", Value::Predicate(PREDICATE_TRUE))?
        .set("rs1", Value::Gpr(1))?
        .set("rs2", Value::Gpr(2))?
        .build()?
        .word();
    assert_eq!(
        asm::text(&crate::decode(pt_word)?),
        "pt = cmp.eq r1, r2 : u64"
    );

    Ok(())
}
