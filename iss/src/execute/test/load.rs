use super::TestResult;
use crate::execute::{ControlFlow, Effect, ExecuteError, Writeback, execute};
use crate::memory::{Memory, MemoryAccess, MemoryError, MemoryOp};
use crate::regs::Regs;
use isa::test_utils::{LoadFields, load};
use isa::{AccessWidth, AddressSpace, CachePolicy, Extension, PREDICATE_TRUE};

fn base_fields() -> LoadFields {
    LoadFields {
        space: AddressSpace::Global,
        width: AccessWidth::W32,
        cache: CachePolicy::Ca,
        pred: PREDICATE_TRUE,
        pred_inv: false,
        rd: 3,
        base: 2,
        ext: Extension::Zero,
        offset: 0,
    }
}

#[test]
fn negated_predicate_load_inverts_guard_and_short_circuits_on_negated_pt()
-> TestResult {
    let mut memory = Memory::new();
    memory.load(AddressSpace::Global, 0x1000, &[0x2a, 0x00, 0x00, 0x00])?;

    let mut regs = Regs::RESET;
    regs.write_gpr(2, 0x1000);
    regs.write_predicate(0, false);

    let active = load(LoadFields {
        pred: 0,
        pred_inv: true,
        ..base_fields()
    })?;
    let eff = execute(&active, &mut regs, &mut memory)?;
    assert_eq!(
        eff.writeback,
        Some(Writeback::Gpr {
            register: 3,
            value: 0x2a,
        })
    );

    regs.write_gpr(2, u64::MAX);
    let negated_pt = load(LoadFields {
        pred: PREDICATE_TRUE,
        pred_inv: true,
        offset: 16,
        ..base_fields()
    })?;
    assert_eq!(
        execute(&negated_pt, &mut regs, &mut memory)?.writeback,
        None
    );
    assert_eq!(regs.read_gpr(3), 0x2a);

    Ok(())
}

#[test]
fn predicated_false_load_short_circuits_without_address_or_memory_checks()
-> TestResult {
    let mut regs = Regs::RESET;
    regs.write_gpr(2, u64::MAX);
    regs.write_gpr(3, 0xdead_beef_cafe_babe);
    let reference = regs.clone();
    let mut memory = Memory::new();

    // A false predicate skips overflowing and unmapped loads without error.
    let instruction = load(LoadFields {
        pred: 0,
        offset: 16,
        ..base_fields()
    })?;

    assert_eq!(
        execute(&instruction, &mut regs, &mut memory)?,
        Effect {
            writeback: None,
            memory: None,
            control: ControlFlow::Next,
        }
    );
    assert_eq!(regs, reference);

    // A false predicate skips unaligned loads without error.
    let mut regs2 = Regs::RESET;
    regs2.write_gpr(2, 0x1001);
    regs2.write_gpr(3, 0x1234);
    let reference2 = regs2.clone();
    let unaligned_inst = load(LoadFields {
        pred: 1,
        width: AccessWidth::W64,
        ..base_fields()
    })?;

    assert_eq!(
        execute(&unaligned_inst, &mut regs2, &mut memory)?,
        Effect {
            writeback: None,
            memory: None,
            control: ControlFlow::Next,
        }
    );
    assert_eq!(regs2, reference2);

    Ok(())
}

#[test]
fn load_widens_zero_and_sign_and_records_raw_memory_value() -> TestResult {
    let mut memory = Memory::new();
    memory.load(
        AddressSpace::Global,
        0x1000,
        &[0x80, 0x7f, 0x00, 0x80, 0xff, 0xff, 0xff, 0x80],
    )?;

    let cases = [
        (
            AccessWidth::W8,
            Extension::Zero,
            0x1000_u64,
            0x80_u64,
            0x80_u64,
        ),
        (
            AccessWidth::W8,
            Extension::Sign,
            0x1000,
            0xffff_ffff_ffff_ff80,
            0x80,
        ),
        (AccessWidth::W8, Extension::Sign, 0x1001, 0x7f, 0x7f),
        (AccessWidth::W16, Extension::Zero, 0x1002, 0x8000, 0x8000),
        (
            AccessWidth::W16,
            Extension::Sign,
            0x1002,
            0xffff_ffff_ffff_8000,
            0x8000,
        ),
        (
            AccessWidth::W32,
            Extension::Zero,
            0x1004,
            0x80ff_ffff,
            0x80ff_ffff,
        ),
        (
            AccessWidth::W32,
            Extension::Sign,
            0x1004,
            0xffff_ffff_80ff_ffff,
            0x80ff_ffff,
        ),
        (
            AccessWidth::W64,
            Extension::Zero,
            0x1000,
            0x80ff_ffff_8000_7f80,
            0x80ff_ffff_8000_7f80,
        ),
        (
            AccessWidth::W64,
            Extension::Sign,
            0x1000,
            0x80ff_ffff_8000_7f80,
            0x80ff_ffff_8000_7f80,
        ),
    ];

    for (width, ext, addr, expected_rd, expected_raw) in cases {
        let mut regs = Regs::RESET;
        regs.write_predicate(2, true);
        regs.write_gpr(4, addr - 8);

        let instruction = load(LoadFields {
            width,
            ext,
            pred: 2,
            rd: 5,
            base: 4,
            offset: 8,
            ..base_fields()
        })?;

        let effect = execute(&instruction, &mut regs, &mut memory)?;
        assert_eq!(
            effect,
            Effect {
                writeback: Some(Writeback::Gpr {
                    register: 5,
                    value: expected_rd,
                }),
                memory: Some(MemoryAccess {
                    op: MemoryOp::Read,
                    space: AddressSpace::Global,
                    address: addr,
                    width,
                    value: expected_raw,
                    cache: CachePolicy::Ca,
                }),
                control: ControlFlow::Next,
            }
        );
        assert_eq!(regs.read_gpr(5), expected_rd);
    }

    Ok(())
}

#[test]
fn load_supports_all_spaces_cache_policies_offsets_and_base_aliasing()
-> TestResult {
    let mut memory = Memory::new();
    for (idx, &space) in AddressSpace::ALL.iter().enumerate() {
        let byte = u8::try_from(idx + 0x10)?;
        memory.load(space, 0x1000, &[byte, 0x00, 0x00, 0x00])?;
    }
    memory.load(AddressSpace::Shared, 0x1_0000_0000 - 8_388_608, &[0x11; 4])?;
    memory.load(AddressSpace::Shared, 0x1_0000_0000 + 8_388_607, &[0x22])?;

    let load_caches = [
        CachePolicy::Ca,
        CachePolicy::Cg,
        CachePolicy::Cs,
        CachePolicy::Lu,
        CachePolicy::Cv,
    ];

    for (idx, (&space, &cache)) in AddressSpace::ALL
        .iter()
        .zip(load_caches.iter().cycle())
        .enumerate()
    {
        let mut regs = Regs::RESET;
        regs.write_gpr(2, 0x1004);
        let instruction = load(LoadFields {
            space,
            cache,
            rd: 2,
            base: 2,
            offset: -4,
            ..base_fields()
        })?;
        let expected = u64::try_from(idx + 0x10)?;
        let effect = execute(&instruction, &mut regs, &mut memory)?;
        assert_eq!(
            effect,
            Effect {
                writeback: Some(Writeback::Gpr {
                    register: 2,
                    value: expected,
                }),
                memory: Some(MemoryAccess {
                    op: MemoryOp::Read,
                    space,
                    address: 0x1000,
                    width: AccessWidth::W32,
                    value: expected,
                    cache,
                }),
                control: ControlFlow::Next,
            }
        );
        assert_eq!(regs.read_gpr(2), expected);
    }

    // Signed 24-bit offset bounds resolve without overflow.
    let mut regs = Regs::RESET;
    regs.write_gpr(2, 0x1_0000_0000);
    let min_off = load(LoadFields {
        space: AddressSpace::Shared,
        offset: -8_388_608,
        ..base_fields()
    })?;
    assert_eq!(
        execute(&min_off, &mut regs, &mut memory)?.writeback,
        Some(Writeback::Gpr {
            register: 3,
            value: 0x1111_1111,
        })
    );

    let max_off = load(LoadFields {
        space: AddressSpace::Shared,
        width: AccessWidth::W8,
        offset: 8_388_607,
        ..base_fields()
    })?;
    assert_eq!(
        execute(&max_off, &mut regs, &mut memory)?.writeback,
        Some(Writeback::Gpr {
            register: 3,
            value: 0x22,
        })
    );

    Ok(())
}

#[test]
fn load_to_r0_performs_memory_read_and_drops_writeback() -> TestResult {
    let mut memory = Memory::new();
    memory.load(AddressSpace::Local, 0x2000, &[0xef, 0xbe, 0xad, 0xde])?;

    let mut regs = Regs::RESET;
    regs.write_gpr(2, 0x2000);
    let instruction = load(LoadFields {
        space: AddressSpace::Local,
        cache: CachePolicy::Lu,
        rd: 0,
        ..base_fields()
    })?;

    let effect = execute(&instruction, &mut regs, &mut memory)?;
    assert_eq!(
        effect,
        Effect {
            writeback: None,
            memory: Some(MemoryAccess {
                op: MemoryOp::Read,
                space: AddressSpace::Local,
                address: 0x2000,
                width: AccessWidth::W32,
                value: 0xdead_beef,
                cache: CachePolicy::Lu,
            }),
            control: ControlFlow::Next,
        }
    );
    assert_eq!(regs.read_gpr(0), 0);

    // A load targeting `r0` still faults on unmapped memory.
    let unmapped = load(LoadFields {
        space: AddressSpace::Local,
        rd: 0,
        offset: 8,
        ..base_fields()
    })?;
    assert_eq!(
        execute(&unmapped, &mut regs, &mut memory),
        Err(ExecuteError::Memory(MemoryError::Unmapped {
            space: AddressSpace::Local,
            address: 0x2008,
            width: AccessWidth::W32,
        }))
    );

    Ok(())
}

#[test]
fn failing_load_leaves_registers_unchanged() -> TestResult {
    let mut memory = Memory::new();
    memory.load(AddressSpace::Global, 0x1000, &[1, 2, 3, 4])?;

    // Address overflow leaves the registers unchanged.
    for (base, offset) in [(u64::MAX, 1_i32), (0_u64, -1_i32)] {
        let mut regs = Regs::RESET;
        regs.write_gpr(2, base);
        regs.write_gpr(3, 0x9999);
        let reference = regs.clone();

        let instruction = load(LoadFields {
            offset,
            ..base_fields()
        })?;
        assert_eq!(
            execute(&instruction, &mut regs, &mut memory),
            Err(ExecuteError::AddressOverflow { base, offset })
        );
        assert_eq!(regs, reference);
    }

    // An unaligned read leaves the registers unchanged.
    let mut regs = Regs::RESET;
    regs.write_gpr(2, 0x1001);
    regs.write_gpr(3, 0x8888);
    let reference = regs.clone();
    let unaligned = load(base_fields())?;
    assert_eq!(
        execute(&unaligned, &mut regs, &mut memory),
        Err(ExecuteError::Memory(MemoryError::Unaligned {
            space: AddressSpace::Global,
            address: 0x1001,
            width: AccessWidth::W32,
        }))
    );
    assert_eq!(regs, reference);

    // An unmapped read leaves the registers unchanged.
    let mut regs = Regs::RESET;
    regs.write_gpr(2, 0x2000);
    regs.write_gpr(3, 0x7777);
    let reference = regs.clone();
    let unmapped = load(base_fields())?;
    assert_eq!(
        execute(&unmapped, &mut regs, &mut memory),
        Err(ExecuteError::Memory(MemoryError::Unmapped {
            space: AddressSpace::Global,
            address: 0x2000,
            width: AccessWidth::W32,
        }))
    );
    assert_eq!(regs, reference);

    Ok(())
}
