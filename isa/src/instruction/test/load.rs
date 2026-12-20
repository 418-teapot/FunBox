use crate::test::{TestResult, spec};
use crate::test_utils::{LoadFields, load};
use crate::{
    AccessWidth, AddressSpace, CachePolicy, Error, Extension, Instruction,
    PREDICATE_TRUE, Value, decode,
};

const FULL: LoadFields = LoadFields {
    space: AddressSpace::Param,
    width: AccessWidth::W64,
    cache: CachePolicy::Cv,
    pred: PREDICATE_TRUE,
    pred_inv: false,
    rd: 63,
    base: 62,
    ext: Extension::Sign,
    offset: -1,
};

const ZERO: LoadFields = LoadFields {
    space: AddressSpace::Generic,
    width: AccessWidth::W8,
    cache: CachePolicy::Ca,
    pred: 0,
    pred_inv: false,
    rd: 0,
    base: 0,
    ext: Extension::Zero,
    offset: 0,
};

#[test]
fn load_encodes_documented_word_and_accessors() -> TestResult {
    let built = load(FULL)?;

    assert_eq!(built.word(), 0x01de_7ffe_01ff_ffff);
    assert_eq!(built.space_of("space"), Some(AddressSpace::Param));
    assert_eq!(built.width_of("width"), Some(AccessWidth::W64));
    assert_eq!(built.cache_of("cache"), Some(CachePolicy::Cv));
    assert_eq!(built.predicate_of("pred"), Some(PREDICATE_TRUE));
    assert_eq!(built.gpr_of("rd"), Some(63));
    assert_eq!(built.gpr_of("base"), Some(62));
    assert_eq!(built.extension_of("ext"), Some(Extension::Sign));
    assert_eq!(built.offset_of("offset"), Some(-1));
    assert_eq!(built.flag_of("pred_inv"), Some(false));

    let inverted = load(LoadFields {
        pred_inv: true,
        ..FULL
    })?;
    assert_eq!(inverted.word(), built.word() | (1 << 25));
    assert_eq!(inverted.flag_of("pred_inv"), Some(true));
    assert_eq!(decode(inverted.word())?, inverted);

    Ok(())
}

#[test]
fn offset_field_encodes_signed_24bit_bounds() -> TestResult {
    let spec = spec("load")?;
    let cases = [
        (-8_388_608, 0x0180_0000_0080_0000_u64),
        (-1, 0x0180_0000_00ff_ffff),
        (0, 0x0180_0000_0000_0000),
        (1, 0x0180_0000_0000_0001),
        (8_388_607, 0x0180_0000_007f_ffff),
    ];

    for (offset, word) in cases {
        let built = load(LoadFields { offset, ..ZERO })?;

        assert_eq!(built.word(), word);
        assert_eq!(built.offset_of("offset"), Some(offset));
        assert_eq!(
            Instruction::new(spec, word)?.offset_of("offset"),
            Some(offset)
        );
    }

    for offset in [-8_388_609, 8_388_608, i32::MIN, i32::MAX] {
        assert_eq!(
            spec.builder().set("offset", Value::Offset(offset)).err(),
            Some(Error::TooWide("offset".to_owned()))
        );
    }

    Ok(())
}

#[test]
fn every_space_width_cache_and_extension_round_trips() -> TestResult {
    for space in AddressSpace::ALL.iter().copied() {
        for width in AccessWidth::ALL.iter().copied() {
            for cache in [
                CachePolicy::Ca,
                CachePolicy::Cg,
                CachePolicy::Cs,
                CachePolicy::Lu,
                CachePolicy::Cv,
            ] {
                for ext in Extension::ALL.iter().copied() {
                    let built = load(LoadFields {
                        space,
                        width,
                        cache,
                        ext,
                        ..FULL
                    })?;
                    assert_eq!(decode(built.word())?, built);
                }
            }
        }
    }

    Ok(())
}

#[test]
fn load_rejects_store_only_cache_policies() -> TestResult {
    let load_spec = spec("load")?;
    let base_word = load(FULL)?.word();
    let cache_mask = load_spec
        .field("cache")
        .ok_or("missing cache field")?
        .mask();

    for policy in [CachePolicy::Wb, CachePolicy::Wt] {
        assert_eq!(
            load_spec.builder().set("cache", Value::Cache(policy)).err(),
            Some(Error::UnsupportedValue("cache".to_owned()))
        );

        let word = (base_word & !cache_mask) | (policy.code() << 47);
        assert_eq!(decode(word), Err(Error::InvalidEncoding));
        assert_eq!(
            Instruction::new(load_spec, word),
            Err(Error::InvalidEncoding)
        );
    }

    Ok(())
}
