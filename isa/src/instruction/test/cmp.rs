use crate::test::TestResult;
use crate::test_utils::{cmp, cmp_imm};
use crate::{Condition, PREDICATE_TRUE, Type, Value, decode};

#[test]
fn cmp_encodes_documented_words_and_accessors() -> TestResult {
    let rr_min = cmp(Type::U64, Condition::Oeq, 0, 1, 2)?;
    assert_eq!(rr_min.word(), 0x2000_4001_0800_0000);
    assert_eq!(rr_min.type_of("type"), Some(Type::U64));
    assert_eq!(rr_min.condition_of("cond"), Some(Condition::Oeq));
    assert_eq!(rr_min.value("cond"), Some(Value::Condition(Condition::Oeq)));
    assert_eq!(rr_min.predicate_of("pd"), Some(0));
    assert_eq!(rr_min.gpr_of("rs1"), Some(1));
    assert_eq!(rr_min.gpr_of("rs2"), Some(2));
    assert_eq!(decode(rr_min.word())?, rr_min);

    let rr_full = cmp(Type::F32, Condition::True, PREDICATE_TRUE, 63, 62)?;
    assert_eq!(rr_full.word(), 0x2023_c1ff_f800_0000);
    assert_eq!(rr_full.condition_of("cond"), Some(Condition::True));
    assert_eq!(rr_full.predicate_of("pd"), Some(PREDICATE_TRUE));
    assert_eq!(decode(rr_full.word())?, rr_full);

    let ri = cmp_imm(Type::S32, Condition::Olt, 3, 5, 0xdead_beef)?;
    assert_eq!(ri.word(), 0x208d_00c5_dead_beef);
    assert_eq!(ri.type_of("type"), Some(Type::S32));
    assert_eq!(ri.condition_of("cond"), Some(Condition::Olt));
    assert_eq!(ri.predicate_of("pd"), Some(3));
    assert_eq!(ri.gpr_of("rs1"), Some(5));
    assert_eq!(ri.immediate_of("imm"), Some(0xdead_beef));
    assert_eq!(decode(ri.word())?, ri);

    Ok(())
}

#[test]
fn every_condition_and_predicate_round_trips_through_decode() -> TestResult {
    for cond in Condition::ALL.iter().copied() {
        for pd in 0..=PREDICATE_TRUE {
            let reg = cmp(Type::F16, cond, pd, 4, 9)?;
            let decoded_reg = decode(reg.word())?;
            assert_eq!(decoded_reg.condition_of("cond"), Some(cond));
            assert_eq!(decoded_reg.predicate_of("pd"), Some(pd));

            let imm = cmp_imm(Type::Bf16, cond, pd, 4, 0x1234_5678)?;
            let decoded_imm = decode(imm.word())?;
            assert_eq!(decoded_imm.condition_of("cond"), Some(cond));
            assert_eq!(decoded_imm.predicate_of("pd"), Some(pd));
        }
    }

    Ok(())
}
