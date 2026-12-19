use std::cmp::Ordering;

use crate::Condition;

#[test]
fn conditions_carry_the_documented_codes_and_names() {
    let rows = [
        (Condition::False, 0_u64, "false", None),
        (Condition::Oeq, 1, "oeq", Some("eq")),
        (Condition::Ogt, 2, "ogt", Some("gt")),
        (Condition::Oge, 3, "oge", Some("ge")),
        (Condition::Olt, 4, "olt", Some("lt")),
        (Condition::Ole, 5, "ole", Some("le")),
        (Condition::One, 6, "one", Some("ne")),
        (Condition::Ord, 7, "ord", None),
        (Condition::Uno, 8, "uno", None),
        (Condition::Ueq, 9, "ueq", None),
        (Condition::Ugt, 10, "ugt", None),
        (Condition::Uge, 11, "uge", None),
        (Condition::Ult, 12, "ult", None),
        (Condition::Ule, 13, "ule", None),
        (Condition::Une, 14, "une", None),
        (Condition::True, 15, "true", None),
    ];

    assert_eq!(Condition::EQ_BIT, 1);
    assert_eq!(Condition::GT_BIT, 2);
    assert_eq!(Condition::LT_BIT, 4);
    assert_eq!(Condition::UNO_BIT, 8);
    assert_eq!(Condition::ALL.len(), rows.len());
    assert_eq!(Condition::from_code(16), None);

    for (index, (cond, code, float_name, int_name)) in
        rows.into_iter().enumerate()
    {
        assert_eq!(Condition::ALL[index], cond);
        assert_eq!(cond.code(), code);
        assert_eq!(Condition::from_code(code), Some(cond));
        assert_eq!(cond.float_name(), float_name);
        assert_eq!(Condition::from_float_name(float_name), Some(cond));
        assert_eq!(cond.int_name(), int_name);
        assert_eq!(cond.is_int_supported(), int_name.is_some());

        if let Some(name) = int_name {
            assert_eq!(Condition::from_int_name(name), Some(cond));
            assert_eq!(Condition::from_float_name(name), None);
        } else {
            assert_eq!(Condition::from_int_name(float_name), None);
        }
    }

    assert_eq!(Condition::from_float_name("eq"), None);
    assert_eq!(Condition::from_int_name("oeq"), None);
}

#[test]
fn condition_mask_matches_orderings_and_unordered() {
    let expected = [
        (Condition::False, [false, false, false, false]),
        (Condition::Oeq, [true, false, false, false]),
        (Condition::Ogt, [false, true, false, false]),
        (Condition::Oge, [true, true, false, false]),
        (Condition::Olt, [false, false, true, false]),
        (Condition::Ole, [true, false, true, false]),
        (Condition::One, [false, true, true, false]),
        (Condition::Ord, [true, true, true, false]),
        (Condition::Uno, [false, false, false, true]),
        (Condition::Ueq, [true, false, false, true]),
        (Condition::Ugt, [false, true, false, true]),
        (Condition::Uge, [true, true, false, true]),
        (Condition::Ult, [false, false, true, true]),
        (Condition::Ule, [true, false, true, true]),
        (Condition::Une, [false, true, true, true]),
        (Condition::True, [true, true, true, true]),
    ];

    for (cond, [eq, gt, lt, uno]) in expected {
        assert_eq!(cond.matches(Some(Ordering::Equal)), eq, "{cond:?} eq");
        assert_eq!(cond.matches(Some(Ordering::Greater)), gt, "{cond:?} gt");
        assert_eq!(cond.matches(Some(Ordering::Less)), lt, "{cond:?} lt");
        assert_eq!(cond.matches(None), uno, "{cond:?} uno");
    }
}
