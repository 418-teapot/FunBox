use crate::Type;

#[test]
fn types_carry_the_documented_codes() {
    // Type, name, code, width, signedness and class.
    let rows = [
        (Type::U64, "u64", 0, 64, Some(false), "integer"),
        (Type::S64, "s64", 1, 64, Some(true), "integer"),
        (Type::U32, "u32", 2, 32, Some(false), "integer"),
        (Type::S32, "s32", 3, 32, Some(true), "integer"),
        (Type::U16, "u16", 4, 16, Some(false), "integer"),
        (Type::S16, "s16", 5, 16, Some(true), "integer"),
        (Type::U8, "u8", 6, 8, Some(false), "integer"),
        (Type::S8, "s8", 7, 8, Some(true), "integer"),
        (Type::F32, "f32", 8, 32, None, "float"),
        (Type::Tf32, "tf32", 9, 32, None, "float"),
        (Type::F16, "f16", 10, 16, None, "float"),
        (Type::Bf16, "bf16", 11, 16, None, "float"),
        (Type::F8e8m0fnu, "f8e8m0fnu", 12, 8, None, "float"),
        (Type::F8e5m2, "f8e5m2", 13, 8, None, "float"),
        (Type::F8e5m2fnuz, "f8e5m2fnuz", 14, 8, None, "float"),
        (Type::F8e4m3fn, "f8e4m3fn", 15, 8, None, "float"),
        (Type::F8e4m3fnuz, "f8e4m3fnuz", 16, 8, None, "float"),
        (Type::F6e3m2fn, "f6e3m2fn", 17, 6, None, "float"),
        (Type::F6e2m3fn, "f6e2m3fn", 18, 6, None, "float"),
        (Type::F4e2m1fn, "f4e2m1fn", 19, 4, None, "float"),
        (Type::Bool, "bool", 31, 1, None, "bool"),
    ];

    assert_eq!(Type::ALL.len(), rows.len(), "the ISA has other types");

    for (kind, name, code, width, signed, class) in rows {
        assert_eq!(kind.name(), name, "the name of {kind:?}");
        assert_eq!(kind.code(), code, "the code of {name}");
        assert_eq!(Type::from_code(code), Some(kind), "the type of {code}");
        assert_eq!(Type::from_name(name), Some(kind), "the type of {name}");
        assert_eq!(kind.width(), width, "the width of {name}");
        assert_eq!(kind.signedness(), signed, "the signedness of {name}");
        assert_eq!(
            kind.is_integer(),
            class == "integer",
            "the class of {name}"
        );
        assert_eq!(kind.is_float(), class == "float", "the class of {name}");
    }

    for legacy in ["i64", "i32", "i16", "i8"] {
        assert_eq!(
            Type::from_name(legacy),
            None,
            "legacy type {legacy} should not be accepted"
        );
    }
}
