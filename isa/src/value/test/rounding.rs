use crate::RoundingMode;

#[test]
fn rounding_modes_carry_the_documented_codes() {
    let rows = [
        (RoundingMode::None, "none", 0),
        (RoundingMode::Rne, "rne", 1),
        (RoundingMode::Rtz, "rtz", 2),
        (RoundingMode::Rdn, "rdn", 3),
        (RoundingMode::Rup, "rup", 4),
        (RoundingMode::Rmm, "rmm", 5),
    ];

    assert_eq!(
        RoundingMode::ALL.len(),
        rows.len(),
        "the ISA has other rounding modes"
    );

    for (mode, name, code) in rows {
        assert_eq!(mode.name(), name, "the name of {mode:?}");
        assert_eq!(mode.code(), code, "the code of {name}");
        assert_eq!(
            RoundingMode::from_code(code),
            Some(mode),
            "the mode of {code}"
        );
        assert_eq!(
            RoundingMode::from_name(name),
            Some(mode),
            "the mode of {name}"
        );
    }
}
