use crate::value::{offset_bounds, offset_code, offset_from_code};
use crate::{AccessWidth, AddressSpace, CachePolicy, Extension, Operation};

#[test]
fn memory_vocabulary_carries_the_documented_codes() {
    let spaces = [
        (AddressSpace::Generic, "generic", 0),
        (AddressSpace::Global, "global", 1),
        (AddressSpace::Shared, "shared", 2),
        (AddressSpace::Local, "local", 3),
        (AddressSpace::Const, "const", 4),
        (AddressSpace::Param, "param", 5),
    ];
    assert_eq!(AddressSpace::COUNT, spaces.len());
    assert_eq!(AddressSpace::ALL.len(), AddressSpace::COUNT);
    for (index, (space, name, code)) in spaces.into_iter().enumerate() {
        assert_eq!((space.name(), space.code()), (name, code));
        assert_eq!(space.index(), index);
        assert_eq!(u64::try_from(space.index()), Ok(space.code()));
        assert_eq!(AddressSpace::ALL[space.index()], space);
        assert_eq!(AddressSpace::from_code(code), Some(space));
        assert_eq!(AddressSpace::from_name(name), Some(space));
    }
    assert_eq!(AddressSpace::from_code(6), None);

    let policies = [
        (CachePolicy::Ca, "ca", 0),
        (CachePolicy::Cg, "cg", 1),
        (CachePolicy::Cs, "cs", 2),
        (CachePolicy::Lu, "lu", 3),
        (CachePolicy::Cv, "cv", 4),
        (CachePolicy::Wb, "wb", 5),
        (CachePolicy::Wt, "wt", 6),
    ];
    assert_eq!(CachePolicy::ALL.len(), policies.len());
    for (policy, name, code) in policies {
        assert_eq!((policy.name(), policy.code()), (name, code));
        assert_eq!(CachePolicy::from_code(code), Some(policy));
        assert_eq!(CachePolicy::from_name(name), Some(policy));
    }
    assert_eq!(CachePolicy::from_code(7), None);

    let widths = [
        (AccessWidth::W8, 0, 8),
        (AccessWidth::W16, 1, 16),
        (AccessWidth::W32, 2, 32),
        (AccessWidth::W64, 3, 64),
    ];
    assert_eq!(AccessWidth::ALL.len(), widths.len());
    for (width, code, bits) in widths {
        assert_eq!((width.code(), width.bits()), (code, bits));
        assert_eq!(u32::try_from(width.bytes()), Ok(width.bits() / 8));
        assert_eq!(AccessWidth::from_code(code), Some(width));
        assert_eq!(AccessWidth::from_bits(bits), Some(width));
    }
    assert_eq!(AccessWidth::from_code(4), None);
    assert_eq!(AccessWidth::from_bits(4), None);

    let extensions = [(Extension::Zero, 0), (Extension::Sign, 1)];
    assert_eq!(Extension::ALL.len(), extensions.len());
    for (ext, code) in extensions {
        assert_eq!(ext.code(), code);
        assert_eq!(Extension::from_code(code), Some(ext));
    }
    assert_eq!(Extension::from_code(2), None);
}

#[test]
fn signed_offsets_encode_and_decode_for_any_width() {
    assert_eq!(offset_bounds(0), None);
    assert_eq!(offset_bounds(33), None);
    assert_eq!(offset_bounds(24), Some((-8_388_608, 8_388_607)));
    assert_eq!(offset_bounds(32), Some((i32::MIN, i32::MAX)));

    let cases = [
        (1, -1, 0x1_u64),
        (8, -128, 0x80),
        (16, -1, 0xffff),
        (24, -8_388_608, 0x0080_0000),
        (24, -1, 0x00ff_ffff),
        (24, 8_388_607, 0x007f_ffff),
        (32, i32::MIN, 0x8000_0000),
        (32, i32::MAX, 0x7fff_ffff),
    ];

    for (bits, value, code) in cases {
        assert_eq!(offset_code(value, bits), Some(code));
        assert_eq!(offset_from_code(code, bits), Some(value));
    }

    assert_eq!(offset_code(-129, 8), None);
    assert_eq!(offset_code(8_388_608, 24), None);
    assert_eq!(offset_from_code(1 << 24, 24), None);
    assert_eq!(offset_from_code(0, 0), None);
}

#[test]
fn address_space_and_cache_policy_follow_operation_rules() {
    for space in [
        AddressSpace::Generic,
        AddressSpace::Global,
        AddressSpace::Shared,
        AddressSpace::Local,
    ] {
        assert!(space.is_writable());
        assert!(space.supports(Operation::Load));
        assert!(space.supports(Operation::Store));
        assert!(!space.supports(Operation::Add));
        assert!(!space.supports(Operation::Cmp));
        assert!(!space.supports(Operation::Br));
        assert!(!space.supports(Operation::Exit));
    }

    for space in [AddressSpace::Const, AddressSpace::Param] {
        assert!(!space.is_writable());
        assert!(space.supports(Operation::Load));
        assert!(!space.supports(Operation::Store));
        assert!(!space.supports(Operation::Add));
        assert!(!space.supports(Operation::Cmp));
        assert!(!space.supports(Operation::Br));
        assert!(!space.supports(Operation::Exit));
    }

    for policy in [
        CachePolicy::Ca,
        CachePolicy::Cg,
        CachePolicy::Cs,
        CachePolicy::Lu,
        CachePolicy::Cv,
    ] {
        assert!(policy.supports(Operation::Load));
        assert!(!policy.supports(Operation::Add));
        assert!(!policy.supports(Operation::Cmp));
        assert!(!policy.supports(Operation::Br));
        assert!(!policy.supports(Operation::Exit));
    }
    for policy in [CachePolicy::Wb, CachePolicy::Wt] {
        assert!(!policy.supports(Operation::Load));
    }

    for policy in [
        CachePolicy::Wb,
        CachePolicy::Cg,
        CachePolicy::Cs,
        CachePolicy::Wt,
    ] {
        assert!(policy.supports(Operation::Store));
        assert!(!policy.supports(Operation::Add));
        assert!(!policy.supports(Operation::Cmp));
        assert!(!policy.supports(Operation::Br));
        assert!(!policy.supports(Operation::Exit));
    }
    for policy in [CachePolicy::Ca, CachePolicy::Lu, CachePolicy::Cv] {
        assert!(!policy.supports(Operation::Store));
    }

    assert_eq!(
        CachePolicy::default_for(Operation::Load),
        Some(CachePolicy::Ca)
    );
    assert_eq!(
        CachePolicy::default_for(Operation::Store),
        Some(CachePolicy::Wb)
    );
    assert_eq!(CachePolicy::default_for(Operation::Add), None);
    assert_eq!(CachePolicy::default_for(Operation::Cmp), None);
    assert_eq!(CachePolicy::default_for(Operation::Br), None);
    assert_eq!(CachePolicy::default_for(Operation::Exit), None);
}
