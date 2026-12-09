use super::{Memory, MemoryError};
use isa::{AccessWidth, AddressSpace};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn reads_little_endian_values_across_widths() -> TestResult {
    let mut memory = Memory::new();
    memory.load(
        AddressSpace::Global,
        0x1000,
        &[0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88],
    )?;

    assert_eq!(
        memory.read(AddressSpace::Global, 0x1000, AccessWidth::W8)?,
        0x11
    );
    assert_eq!(
        memory.read(AddressSpace::Global, 0x1001, AccessWidth::W8)?,
        0x22
    );
    assert_eq!(
        memory.read(AddressSpace::Global, 0x1000, AccessWidth::W16)?,
        0x2211
    );
    assert_eq!(
        memory.read(AddressSpace::Global, 0x1002, AccessWidth::W16)?,
        0x4433
    );
    assert_eq!(
        memory.read(AddressSpace::Global, 0x1000, AccessWidth::W32)?,
        0x4433_2211
    );
    assert_eq!(
        memory.read(AddressSpace::Global, 0x1004, AccessWidth::W32)?,
        0x8877_6655
    );
    assert_eq!(
        memory.read(AddressSpace::Global, 0x1000, AccessWidth::W64)?,
        0x8877_6655_4433_2211
    );

    Ok(())
}

#[test]
fn address_spaces_are_isolated() -> TestResult {
    let mut memory = Memory::new();

    for (index, &space) in AddressSpace::ALL.iter().enumerate() {
        let byte = u8::try_from(index + 1)?;
        memory.load(space, 0x2000, &[byte, 0, 0, 0])?;
    }

    for (index, &space) in AddressSpace::ALL.iter().enumerate() {
        let expected = u64::try_from(index + 1)?;
        assert_eq!(
            memory.read(space, 0x2000, AccessWidth::W32)?,
            expected,
            "{space:?} did not keep its own data"
        );
    }

    let mut only_global = Memory::new();
    only_global.load(AddressSpace::Global, 0x2000, &[1, 2, 3, 4])?;

    for &space in AddressSpace::ALL {
        if space != AddressSpace::Global {
            assert_eq!(
                only_global.read(space, 0x2000, AccessWidth::W32),
                Err(MemoryError::Unmapped {
                    space,
                    address: 0x2000,
                    width: AccessWidth::W32,
                })
            );
        }
    }

    Ok(())
}

#[test]
fn empty_slice_is_noop_and_allows_overlap_checks_to_ignore_it() -> TestResult {
    let mut memory = Memory::new();
    memory.load(AddressSpace::Shared, 0x1000, &[])?;
    memory.load(AddressSpace::Shared, u64::MAX, &[])?;
    memory.load(AddressSpace::Shared, 0x1000, &[0xaa])?;
    memory.load(AddressSpace::Shared, 0x1000, &[])?;

    assert_eq!(
        memory.read(AddressSpace::Shared, 0x1000, AccessWidth::W8)?,
        0xaa
    );

    Ok(())
}

#[test]
fn maps_up_to_u64_max_and_rejects_overflow() -> TestResult {
    let mut memory = Memory::new();
    memory.load(
        AddressSpace::Global,
        u64::MAX - 3,
        &[0xde, 0xad, 0xbe, 0xef],
    )?;

    assert_eq!(
        memory.read(AddressSpace::Global, u64::MAX - 3, AccessWidth::W32)?,
        0xefbe_adde
    );
    assert_eq!(
        memory.read(AddressSpace::Global, u64::MAX, AccessWidth::W8)?,
        0xef
    );

    let err = memory.load(AddressSpace::Local, u64::MAX - 2, &[1, 2, 3, 4]);
    assert_eq!(
        err,
        Err(MemoryError::AddressOverflow {
            space: AddressSpace::Local,
            address: u64::MAX - 2,
            len: 4,
        })
    );

    Ok(())
}

#[test]
fn rejects_overlapping_segments_within_same_space() -> TestResult {
    let mut memory = Memory::new();
    memory.load(AddressSpace::Const, 0x100, &[1, 2, 3, 4])?;

    assert_eq!(
        memory.load(AddressSpace::Const, 0x100, &[9]),
        Err(MemoryError::Overlap {
            space: AddressSpace::Const,
            address: 0x100,
            end: 0x100,
        })
    );
    assert_eq!(
        memory.load(AddressSpace::Const, 0x103, &[9, 10]),
        Err(MemoryError::Overlap {
            space: AddressSpace::Const,
            address: 0x103,
            end: 0x104,
        })
    );
    assert_eq!(
        memory.load(AddressSpace::Const, 0x0fe, &[7, 8, 9]),
        Err(MemoryError::Overlap {
            space: AddressSpace::Const,
            address: 0x0fe,
            end: 0x100,
        })
    );

    // Adjacent segments do not overlap.
    memory.load(AddressSpace::Const, 0x104, &[5, 6, 7, 8])?;
    memory.load(AddressSpace::Const, 0x0fc, &[0xa, 0xb, 0xc, 0xd])?;

    assert_eq!(
        memory.read(AddressSpace::Const, 0x100, AccessWidth::W64)?,
        0x0807_0605_0403_0201
    );
    assert_eq!(
        memory.read(AddressSpace::Const, 0x0fc, AccessWidth::W32)?,
        0x0d0c_0b0a
    );

    Ok(())
}

#[test]
fn cross_segment_read_requires_every_byte_mapped() -> TestResult {
    let mut memory = Memory::new();
    memory.load(AddressSpace::Param, 0x1000, &[0x11, 0x22, 0x33])?;
    memory.load(AddressSpace::Param, 0x1004, &[0x55, 0x66, 0x77, 0x88])?;

    assert_eq!(
        memory.read(AddressSpace::Param, 0x1000, AccessWidth::W32),
        Err(MemoryError::Unmapped {
            space: AddressSpace::Param,
            address: 0x1000,
            width: AccessWidth::W32,
        })
    );
    assert_eq!(
        memory.read(AddressSpace::Param, 0x1000, AccessWidth::W16)?,
        0x2211
    );

    // Filling `0x1003` bridges three adjacent segments for an 8-byte read.
    memory.load(AddressSpace::Param, 0x1003, &[0x44])?;
    assert_eq!(
        memory.read(AddressSpace::Param, 0x1000, AccessWidth::W64)?,
        0x8877_6655_4433_2211
    );

    Ok(())
}

#[test]
fn rejects_unaligned_reads() -> TestResult {
    let mut memory = Memory::new();
    memory.load(AddressSpace::Generic, 0x1000, &[0; 16])?;

    for width in [AccessWidth::W16, AccessWidth::W32, AccessWidth::W64] {
        let bytes = width.bytes() as u64;
        for offset in 1..bytes {
            let addr = 0x1000 + offset;
            assert_eq!(
                memory.read(AddressSpace::Generic, addr, width),
                Err(MemoryError::Unaligned {
                    space: AddressSpace::Generic,
                    address: addr,
                    width,
                })
            );
        }
    }

    Ok(())
}
