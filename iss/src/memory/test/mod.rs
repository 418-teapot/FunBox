use super::{Memory, MemoryError, MemoryOp};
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

#[test]
fn writes_little_endian_values_across_widths_and_truncates() -> TestResult {
    assert_eq!(MemoryOp::Read.name(), "read");
    assert_eq!(MemoryOp::Write.name(), "write");

    let mut memory = Memory::new();
    memory.load(AddressSpace::Global, 0x1000, &[0; 16])?;

    memory.write(AddressSpace::Global, 0x1000, AccessWidth::W8, 0x1234)?;
    memory.write(
        AddressSpace::Global,
        0x1002,
        AccessWidth::W16,
        0xabcd_ef01,
    )?;
    memory.write(
        AddressSpace::Global,
        0x1004,
        AccessWidth::W32,
        0x1122_3344_5566_7788,
    )?;
    memory.write(
        AddressSpace::Global,
        0x1008,
        AccessWidth::W64,
        0x0102_0304_0506_0708,
    )?;

    assert_eq!(
        memory.read(AddressSpace::Global, 0x1000, AccessWidth::W8)?,
        0x34
    );
    assert_eq!(
        memory.read(AddressSpace::Global, 0x1001, AccessWidth::W8)?,
        0x00
    );
    assert_eq!(
        memory.read(AddressSpace::Global, 0x1002, AccessWidth::W16)?,
        0xef01
    );
    assert_eq!(
        memory.read(AddressSpace::Global, 0x1004, AccessWidth::W32)?,
        0x5566_7788
    );
    assert_eq!(
        memory.read(AddressSpace::Global, 0x1008, AccessWidth::W64)?,
        0x0102_0304_0506_0708
    );

    Ok(())
}

#[test]
fn writes_across_adjacent_segments_in_writable_spaces() -> TestResult {
    for space in [
        AddressSpace::Generic,
        AddressSpace::Global,
        AddressSpace::Shared,
        AddressSpace::Local,
    ] {
        let mut memory = Memory::new();
        memory.load(space, 0x1000, &[0; 3])?;
        memory.load(space, 0x1003, &[0])?;
        memory.load(space, 0x1004, &[0; 4])?;

        memory.write(space, 0x1000, AccessWidth::W64, 0x8877_6655_4433_2211)?;
        assert_eq!(
            memory.read(space, 0x1000, AccessWidth::W64)?,
            0x8877_6655_4433_2211
        );
    }

    Ok(())
}

#[test]
fn rejects_writes_to_readonly_spaces_and_leaves_memory_unchanged() -> TestResult
{
    for space in [AddressSpace::Const, AddressSpace::Param] {
        let mut memory = Memory::new();
        memory.load(space, 0x1000, &[0xaa, 0xbb, 0xcc, 0xdd])?;

        let err = memory.write(space, 0x1000, AccessWidth::W32, 0x1122_3344);
        assert_eq!(
            err,
            Err(MemoryError::ReadOnly {
                space,
                address: 0x1000,
                width: AccessWidth::W32,
            })
        );
        if let Err(error) = err {
            let text = error.to_string();
            assert!(text.contains("read-only"), "unexpected error: {text}");
            assert!(text.contains(space.name()), "unexpected error: {text}");
        }

        // Read-only check takes precedence over alignment and mapping checks.
        assert_eq!(
            memory.write(space, 0x2001, AccessWidth::W32, 0),
            Err(MemoryError::ReadOnly {
                space,
                address: 0x2001,
                width: AccessWidth::W32,
            })
        );
        assert_eq!(memory.read(space, 0x1000, AccessWidth::W32)?, 0xddcc_bbaa);
    }

    Ok(())
}

#[test]
fn rejects_unaligned_writes_and_leaves_memory_unchanged() -> TestResult {
    let mut memory = Memory::new();
    memory.load(AddressSpace::Global, 0x1000, &[0xaa; 16])?;

    for width in [AccessWidth::W16, AccessWidth::W32, AccessWidth::W64] {
        let bytes = width.bytes() as u64;
        for offset in 1..bytes {
            let addr = 0x1000 + offset;
            let err = memory.write(AddressSpace::Global, addr, width, 0);
            assert_eq!(
                err,
                Err(MemoryError::Unaligned {
                    space: AddressSpace::Global,
                    address: addr,
                    width,
                })
            );
            if let Err(error) = err {
                assert!(
                    error.to_string().contains("access"),
                    "unexpected error: {error}"
                );
            }
        }
    }

    assert_eq!(
        memory.read(AddressSpace::Global, 0x1000, AccessWidth::W64)?,
        0xaaaa_aaaa_aaaa_aaaa
    );
    assert_eq!(
        memory.read(AddressSpace::Global, 0x1008, AccessWidth::W64)?,
        0xaaaa_aaaa_aaaa_aaaa
    );

    Ok(())
}

#[test]
fn unmapped_write_fails_atomically_without_partial_mutation() -> TestResult {
    let mut memory = Memory::new();
    memory.load(AddressSpace::Global, 0x1000, &[0x11, 0x22, 0x33])?;
    memory.load(AddressSpace::Global, 0x1004, &[0x55, 0x66, 0x77, 0x88])?;

    let err = memory.write(
        AddressSpace::Global,
        0x1000,
        AccessWidth::W64,
        0xdead_beef_cafe_babe,
    );
    assert_eq!(
        err,
        Err(MemoryError::Unmapped {
            space: AddressSpace::Global,
            address: 0x1000,
            width: AccessWidth::W64,
        })
    );
    if let Err(error) = err {
        assert!(
            error.to_string().contains("access"),
            "unexpected error: {error}"
        );
    }

    assert_eq!(
        memory.read(AddressSpace::Global, 0x1000, AccessWidth::W16)?,
        0x2211
    );
    assert_eq!(
        memory.read(AddressSpace::Global, 0x1002, AccessWidth::W8)?,
        0x33
    );
    assert_eq!(
        memory.read(AddressSpace::Global, 0x1004, AccessWidth::W32)?,
        0x8877_6655
    );

    // Mapping up to `u64::MAX` allows writing at the top byte.
    memory.load(AddressSpace::Global, u64::MAX, &[0x00])?;
    memory.write(AddressSpace::Global, u64::MAX, AccessWidth::W8, 0xfe)?;
    assert_eq!(
        memory.read(AddressSpace::Global, u64::MAX, AccessWidth::W8)?,
        0xfe
    );

    Ok(())
}

#[test]
fn read_bytes_handles_zero_length_unaligned_and_cross_segment_ranges()
-> TestResult {
    let mut memory = Memory::new();
    assert_eq!(
        memory.read_bytes(AddressSpace::Global, 0x9999, 0)?,
        Vec::<u8>::new()
    );
    assert_eq!(
        memory.read_bytes(AddressSpace::Global, u64::MAX, 0)?,
        Vec::<u8>::new()
    );

    memory.load(AddressSpace::Const, 0x1000, &[0x10, 0x20, 0x30])?;
    memory.load(AddressSpace::Const, 0x1003, &[0x40, 0x50, 0x60, 0x70])?;
    assert_eq!(
        memory.read_bytes(AddressSpace::Const, 0x1001, 5)?,
        vec![0x20, 0x30, 0x40, 0x50, 0x60]
    );

    memory.load(AddressSpace::Global, u64::MAX - 1, &[0xaa, 0xbb])?;
    assert_eq!(
        memory.read_bytes(AddressSpace::Global, u64::MAX - 1, 2)?,
        vec![0xaa, 0xbb]
    );

    Ok(())
}

#[test]
fn read_bytes_rejects_overflow_and_unmapped_ranges() -> TestResult {
    assert_eq!(
        Memory::new().read_bytes(AddressSpace::Global, 0, usize::MAX),
        Err(MemoryError::UnmappedRange {
            space: AddressSpace::Global,
            address: 0,
            len: usize::MAX,
        })
    );

    let mut memory = Memory::new();
    memory.load(AddressSpace::Global, 0, &[0x11, 0x22, 0x33])?;
    memory.load(AddressSpace::Global, 4, &[0x55, 0x66, 0x77, 0x88])?;
    memory.load(AddressSpace::Global, 0x1000, &[1, 2, 3])?;
    memory.load(AddressSpace::Global, 0x1004, &[5, 6, 7, 8])?;

    assert_eq!(
        memory.read_bytes(AddressSpace::Global, u64::MAX - 1, 3),
        Err(MemoryError::AddressOverflow {
            space: AddressSpace::Global,
            address: u64::MAX - 1,
            len: 3,
        })
    );

    let err = memory.read_bytes(AddressSpace::Global, 0x1000, 8);
    assert_eq!(
        err,
        Err(MemoryError::UnmappedRange {
            space: AddressSpace::Global,
            address: 0x1000,
            len: 8,
        })
    );
    if let Err(error) = err {
        let text = error.to_string();
        assert!(text.contains("unmapped"), "unexpected error: {text}");
        assert!(text.contains("global"), "unexpected error: {text}");
    }

    assert_eq!(
        memory.read_bytes(AddressSpace::Global, 0, usize::MAX),
        Err(MemoryError::UnmappedRange {
            space: AddressSpace::Global,
            address: 0,
            len: usize::MAX,
        })
    );

    let huge_tail_len = usize::MAX - 0x1000;
    assert_eq!(
        memory.read_bytes(AddressSpace::Global, 0x1000, huge_tail_len),
        Err(MemoryError::UnmappedRange {
            space: AddressSpace::Global,
            address: 0x1000,
            len: huge_tail_len,
        })
    );

    Ok(())
}
