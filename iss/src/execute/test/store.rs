use super::TestResult;
use crate::execute::{ControlFlow, Effect, ExecuteError, Writeback, execute};
use crate::memory::{Memory, MemoryAccess, MemoryError, MemoryOp};
use crate::regs::Regs;
use isa::test_utils::{LoadFields, StoreFields, load, store};
use isa::{AccessWidth, AddressSpace, CachePolicy, Extension, PREDICATE_TRUE};

fn base_fields() -> StoreFields {
    StoreFields {
        space: AddressSpace::Global,
        width: AccessWidth::W32,
        cache: CachePolicy::Wb,
        pred: PREDICATE_TRUE,
        pred_inv: false,
        base: 2,
        rs: 3,
        offset: 0,
    }
}

#[test]
fn negated_predicate_store_inverts_guard_and_short_circuits_on_negated_pt()
-> TestResult {
    let mut memory = Memory::new();
    memory.load(AddressSpace::Global, 0x1000, &[0; 4])?;

    let mut regs = Regs::RESET;
    regs.write_gpr(2, 0x1000);
    regs.write_gpr(3, 0xdead_beef);
    regs.write_predicate(0, false);

    let active = store(StoreFields {
        pred: 0,
        pred_inv: true,
        ..base_fields()
    })?;
    let eff = execute(&active, &mut regs, &mut memory)?;
    assert!(eff.memory.is_some());
    assert_eq!(
        memory.read(AddressSpace::Global, 0x1000, AccessWidth::W32)?,
        0xdead_beef
    );

    regs.write_gpr(2, u64::MAX);
    let negated_pt = store(StoreFields {
        pred: PREDICATE_TRUE,
        pred_inv: true,
        offset: 16,
        ..base_fields()
    })?;
    assert!(
        execute(&negated_pt, &mut regs, &mut memory)?
            .memory
            .is_none()
    );

    Ok(())
}

#[test]
fn predicated_false_store_short_circuits_without_address_or_memory_checks()
-> TestResult {
    let mut regs = Regs::RESET;
    regs.write_gpr(2, u64::MAX);
    regs.write_gpr(3, 0xdead_beef_cafe_babe);
    let reference_regs = regs.clone();
    let mut memory = Memory::new();
    memory.load(AddressSpace::Global, 0x1000, &[0xaa; 8])?;
    let reference_mem = memory.clone();

    // A false predicate skips overflowing and unmapped stores without error.
    let overflowing = store(StoreFields {
        pred: 0,
        offset: 16,
        ..base_fields()
    })?;
    assert_eq!(
        execute(&overflowing, &mut regs, &mut memory)?,
        Effect {
            writeback: None,
            memory: None,
            control: ControlFlow::Next,
        }
    );
    assert_eq!(regs, reference_regs);
    assert_eq!(memory, reference_mem);

    // A false predicate skips unaligned stores without error.
    let mut regs2 = Regs::RESET;
    regs2.write_gpr(2, 0x1001);
    regs2.write_gpr(3, 0x1234);
    let unaligned = store(StoreFields {
        pred: 1,
        width: AccessWidth::W64,
        ..base_fields()
    })?;
    assert_eq!(
        execute(&unaligned, &mut regs2, &mut memory)?,
        Effect {
            writeback: None,
            memory: None,
            control: ControlFlow::Next,
        }
    );
    assert_eq!(memory, reference_mem);

    Ok(())
}

#[test]
fn store_truncates_value_by_width_and_writes_little_endian() -> TestResult {
    let mut memory = Memory::new();
    memory.load(AddressSpace::Global, 0x1000, &[0; 16])?;

    let mut regs = Regs::RESET;
    regs.write_predicate(3, true);
    regs.write_gpr(2, 0x1000);
    regs.write_gpr(4, 0x1122_3344_5566_7788);

    let cases = [
        (AccessWidth::W8, 0_i32, 0x1000_u64, 0x88_u64),
        (AccessWidth::W16, 2, 0x1002, 0x7788),
        (AccessWidth::W32, 4, 0x1004, 0x5566_7788),
        (AccessWidth::W64, 8, 0x1008, 0x1122_3344_5566_7788),
    ];

    for (width, offset, addr, expected_value) in cases {
        let instruction = store(StoreFields {
            width,
            pred: 3,
            rs: 4,
            offset,
            ..base_fields()
        })?;
        let effect = execute(&instruction, &mut regs, &mut memory)?;

        assert_eq!(
            effect,
            Effect {
                writeback: None,
                memory: Some(MemoryAccess {
                    op: MemoryOp::Write,
                    space: AddressSpace::Global,
                    address: addr,
                    width,
                    value: expected_value,
                    cache: CachePolicy::Wb,
                }),
                control: ControlFlow::Next,
            }
        );
    }

    assert_eq!(
        memory.read_bytes(AddressSpace::Global, 0x1000, 16)?,
        vec![
            0x88, 0x00, 0x88, 0x77, 0x88, 0x77, 0x66, 0x55, 0x88, 0x77, 0x66,
            0x55, 0x44, 0x33, 0x22, 0x11,
        ]
    );

    Ok(())
}

#[test]
fn store_supports_all_writable_spaces_cache_policies_and_offsets() -> TestResult
{
    let spaces = [
        AddressSpace::Generic,
        AddressSpace::Global,
        AddressSpace::Shared,
        AddressSpace::Local,
    ];
    let caches = [
        CachePolicy::Wb,
        CachePolicy::Cg,
        CachePolicy::Cs,
        CachePolicy::Wt,
    ];

    let mut memory = Memory::new();
    for &space in &spaces {
        memory.load(space, 0x1000, &[0; 8])?;
    }

    for (idx, (&space, &cache)) in spaces.iter().zip(caches.iter()).enumerate()
    {
        let value = u64::try_from(idx + 0x10)?;
        let (base, offset, addr) = if idx % 2 == 0 {
            (0x1004, -4, 0x1000)
        } else {
            (0x1000, 4, 0x1004)
        };
        let mut regs = Regs::RESET;
        regs.write_gpr(2, base);
        regs.write_gpr(3, value);

        let instruction = store(StoreFields {
            space,
            cache,
            offset,
            ..base_fields()
        })?;
        let effect = execute(&instruction, &mut regs, &mut memory)?;

        assert_eq!(
            effect,
            Effect {
                writeback: None,
                memory: Some(MemoryAccess {
                    op: MemoryOp::Write,
                    space,
                    address: addr,
                    width: AccessWidth::W32,
                    value,
                    cache,
                }),
                control: ControlFlow::Next,
            }
        );
        assert_eq!(memory.read(space, addr, AccessWidth::W32)?, value);
    }

    Ok(())
}

#[test]
fn store_reads_r0_as_zero_for_source_and_base_and_loads_back() -> TestResult {
    let mut memory = Memory::new();
    memory.load(AddressSpace::Global, 0x2000, &[0xff; 8])?;

    let mut regs = Regs::RESET;
    let st_zero = store(StoreFields {
        base: 0,
        rs: 0,
        offset: 0x2000,
        ..base_fields()
    })?;
    let st_effect = execute(&st_zero, &mut regs, &mut memory)?;
    assert_eq!(
        st_effect,
        Effect {
            writeback: None,
            memory: Some(MemoryAccess {
                op: MemoryOp::Write,
                space: AddressSpace::Global,
                address: 0x2000,
                width: AccessWidth::W32,
                value: 0,
                cache: CachePolicy::Wb,
            }),
            control: ControlFlow::Next,
        }
    );

    regs.write_gpr(5, 0x8000_1234);
    let st_val = store(StoreFields {
        base: 0,
        rs: 5,
        offset: 0x2004,
        cache: CachePolicy::Wt,
        ..base_fields()
    })?;
    execute(&st_val, &mut regs, &mut memory)?;

    let ld_back = load(LoadFields {
        space: AddressSpace::Global,
        width: AccessWidth::W32,
        cache: CachePolicy::Ca,
        pred: PREDICATE_TRUE,
        pred_inv: false,
        rd: 6,
        base: 0,
        ext: Extension::Sign,
        offset: 0x2004,
    })?;
    let ld_effect = execute(&ld_back, &mut regs, &mut memory)?;
    assert_eq!(
        ld_effect.writeback,
        Some(Writeback::Gpr {
            register: 6,
            value: 0xffff_ffff_8000_1234,
        })
    );
    assert_eq!(
        memory.read(AddressSpace::Global, 0x2000, AccessWidth::W64)?,
        0x8000_1234_0000_0000
    );

    Ok(())
}

#[test]
fn failing_store_leaves_registers_and_memory_unchanged() -> TestResult {
    let mut memory = Memory::new();
    memory.load(AddressSpace::Global, 0x1000, &[0x11, 0x22, 0x33])?;
    let reference_mem = memory.clone();

    // Address overflow leaves registers and memory unchanged.
    for (base, offset) in [(u64::MAX, 1_i32), (0_u64, -1_i32)] {
        let mut regs = Regs::RESET;
        regs.write_gpr(2, base);
        regs.write_gpr(3, 0x9999);
        let reference_regs = regs.clone();

        let instruction = store(StoreFields {
            offset,
            ..base_fields()
        })?;
        assert_eq!(
            execute(&instruction, &mut regs, &mut memory),
            Err(ExecuteError::AddressOverflow { base, offset })
        );
        assert_eq!(regs, reference_regs);
        assert_eq!(memory, reference_mem);
    }

    // An unaligned write leaves registers and memory unchanged.
    let mut regs = Regs::RESET;
    regs.write_gpr(2, 0x1001);
    regs.write_gpr(3, 0xdead_beef);
    let reference_regs = regs.clone();
    let unaligned = store(StoreFields {
        width: AccessWidth::W16,
        ..base_fields()
    })?;
    assert_eq!(
        execute(&unaligned, &mut regs, &mut memory),
        Err(ExecuteError::Memory(MemoryError::Unaligned {
            space: AddressSpace::Global,
            address: 0x1001,
            width: AccessWidth::W16,
        }))
    );
    assert_eq!(regs, reference_regs);
    assert_eq!(memory, reference_mem);

    // A partially mapped write fails atomically and leaves memory unchanged.
    let mut regs = Regs::RESET;
    regs.write_gpr(2, 0x1000);
    regs.write_gpr(3, 0xdead_beef);
    let reference_regs = regs.clone();
    let unmapped = store(base_fields())?;
    assert_eq!(
        execute(&unmapped, &mut regs, &mut memory),
        Err(ExecuteError::Memory(MemoryError::Unmapped {
            space: AddressSpace::Global,
            address: 0x1000,
            width: AccessWidth::W32,
        }))
    );
    assert_eq!(regs, reference_regs);
    assert_eq!(memory, reference_mem);

    Ok(())
}
