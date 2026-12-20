use crate::test::{TestResult, spec};
use crate::test_utils::{StoreFields, store};
use crate::{
    AccessWidth, AddressSpace, CachePolicy, Error, Instruction, PREDICATE_TRUE,
    Value, decode,
};

const FULL: StoreFields = StoreFields {
    space: AddressSpace::Local,
    width: AccessWidth::W64,
    cache: CachePolicy::Wt,
    pred: PREDICATE_TRUE,
    pred_inv: false,
    base: 62,
    rs: 63,
    offset: -1,
};

#[test]
fn store_encodes_documented_word_and_accessors() -> TestResult {
    let built = store(FULL)?;

    assert_eq!(built.word(), 0x30bf_703e_fcff_ffff);
    assert_eq!(built.space_of("space"), Some(AddressSpace::Local));
    assert_eq!(built.width_of("width"), Some(AccessWidth::W64));
    assert_eq!(built.cache_of("cache"), Some(CachePolicy::Wt));
    assert_eq!(built.predicate_of("pred"), Some(PREDICATE_TRUE));
    assert_eq!(built.gpr_of("base"), Some(62));
    assert_eq!(built.gpr_of("rs"), Some(63));
    assert_eq!(built.offset_of("offset"), Some(-1));
    assert_eq!(built.flag_of("pred_inv"), Some(false));

    let inverted = store(StoreFields {
        pred_inv: true,
        ..FULL
    })?;
    assert_eq!(inverted.word(), built.word() | (1 << 25));
    assert_eq!(inverted.flag_of("pred_inv"), Some(true));
    assert_eq!(decode(inverted.word())?, inverted);

    Ok(())
}

#[test]
fn every_writable_space_width_and_supported_cache_round_trips() -> TestResult {
    for space in [
        AddressSpace::Generic,
        AddressSpace::Global,
        AddressSpace::Shared,
        AddressSpace::Local,
    ] {
        for width in AccessWidth::ALL.iter().copied() {
            for cache in [
                CachePolicy::Wb,
                CachePolicy::Cg,
                CachePolicy::Cs,
                CachePolicy::Wt,
            ] {
                let built = store(StoreFields {
                    space,
                    width,
                    cache,
                    ..FULL
                })?;
                assert_eq!(decode(built.word())?, built);
            }
        }
    }

    Ok(())
}

#[test]
fn store_rejects_unsupported_spaces_and_cache_policies() -> TestResult {
    let store_spec = spec("store")?;
    let base_word = store(FULL)?.word();
    let space_mask = store_spec
        .field("space")
        .ok_or("missing space field")?
        .mask();
    let cache_mask = store_spec
        .field("cache")
        .ok_or("missing cache field")?
        .mask();

    for space in [AddressSpace::Const, AddressSpace::Param] {
        assert_eq!(
            store_spec.builder().set("space", Value::Space(space)).err(),
            Some(Error::UnsupportedValue("space".to_owned()))
        );

        let word = (base_word & !space_mask) | (space.code() << 52);
        assert_eq!(decode(word), Err(Error::InvalidEncoding));
        assert_eq!(
            Instruction::new(store_spec, word),
            Err(Error::InvalidEncoding)
        );
    }

    for policy in [CachePolicy::Ca, CachePolicy::Lu, CachePolicy::Cv] {
        assert_eq!(
            store_spec
                .builder()
                .set("cache", Value::Cache(policy))
                .err(),
            Some(Error::UnsupportedValue("cache".to_owned()))
        );

        let word = (base_word & !cache_mask) | (policy.code() << 47);
        assert_eq!(decode(word), Err(Error::InvalidEncoding));
        assert_eq!(
            Instruction::new(store_spec, word),
            Err(Error::InvalidEncoding)
        );
    }

    Ok(())
}
