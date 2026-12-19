use super::{Runner, Step, Writeback};
use crate::execute::ExecuteError;
use crate::memory::{Memory, MemoryAccess, MemoryOp};
use crate::regs::Regs;
use isa::test_utils::{LoadFields, StoreFields, add, add_imm, load, store};
use isa::{
    AccessWidth, AddressSpace, CachePolicy, Extension, PREDICATE_TRUE,
    RoundingMode, Type,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const fn writeback(register: usize, value: u64) -> Writeback {
    Writeback::Gpr { register, value }
}

#[test]
fn program_steps_record_every_writeback() -> TestResult {
    let program = [
        // A write to `r0` is discarded and records nothing.
        add_imm(Type::U64, RoundingMode::None, false, 0, 0, 5)?,
        // A write of the value already held still records the write.
        add_imm(Type::U64, RoundingMode::None, false, 1, 0, 0)?,
        add_imm(Type::U64, RoundingMode::None, false, 1, 1, 3)?,
        add(Type::U64, RoundingMode::None, false, 2, 1, 1)?,
    ];
    let expected = [
        (0, 0, 0, None),
        (1, 8, 8, Some(writeback(1, 0))),
        (2, 16, 16, Some(writeback(1, 3))),
        (3, 24, 24, Some(writeback(2, 6))),
    ];
    let mut runner = Runner::reset();

    for (instruction, (index, offset, pc, writeback)) in
        program.iter().zip(expected)
    {
        let Step {
            step: taken,
            offset: taken_offset,
            pc: taken_pc,
            instruction: executed,
            writeback: recorded,
            memory,
        } = runner.step(instruction)?;

        assert_eq!(index, taken, "step {index} reported another step");
        assert_eq!(
            offset, taken_offset,
            "step {index} reported another offset"
        );
        assert_eq!(pc, taken_pc, "step {index} reported another pc");
        assert_eq!(*instruction, executed, "step {index} ran another word");
        assert_eq!(
            writeback, recorded,
            "step {index} recorded another writeback"
        );
        assert_eq!(memory, None, "step {index} recorded a memory access");
    }

    let mut reference = Regs::RESET;

    reference.write_gpr(1, 3);
    reference.write_gpr(2, 6);
    reference.write_pc(32);

    assert_eq!(
        runner.regs(),
        &reference,
        "the program left wrong registers"
    );

    Ok(())
}

#[test]
fn failing_step_reports_its_position_without_advancing() -> TestResult {
    let good = add_imm(Type::U64, RoundingMode::None, false, 1, 0, 1)?;
    let bad = add(Type::Bool, RoundingMode::None, true, 2, 1, 1)?;
    let mut runner = Runner::reset();

    runner.step(&good)?;

    assert_eq!(runner.regs().read_pc(), 8, "a step did not advance the pc");

    let before = runner.regs().clone();
    let error = match runner.step(&bad) {
        Ok(step) => {
            return Err(format!("step {} was accepted", step.step).into());
        }
        Err(error) => error,
    };

    assert_eq!(error.step, 1, "the failure reported another step");
    assert_eq!(error.offset, 8, "the failure reported another offset");
    assert_eq!(error.instruction, bad, "the failure reported another word");
    assert_eq!(
        error.source,
        ExecuteError::UnsupportedType(Type::Bool),
        "the failure hid the execution error"
    );
    assert_eq!(runner.regs(), &before, "the failed step changed a register");
    assert_eq!(
        format!("{error}"),
        "step 1 at byte offset 8: unsupported type Bool"
    );

    let next = runner.step(&good)?;

    assert_eq!(next.step, 1, "the failed step advanced the count");
    assert_eq!(next.pc, 8, "the retried step reported another pc");
    assert_eq!(
        runner.regs().read_pc(),
        16,
        "the retried step did not advance the pc"
    );

    Ok(())
}

#[test]
fn runner_with_memory_executes_loads_and_records_memory_access() -> TestResult {
    let mut memory = Memory::new();
    memory.load(AddressSpace::Global, 0x1004, &[0x80, 0xff, 0x00, 0x00])?;

    let mut runner = Runner::with_memory(memory.clone());
    assert_eq!(runner.memory(), &memory);

    let set_base = add_imm(Type::U64, RoundingMode::None, false, 1, 0, 0x1000)?;
    let ld_s16 = load(LoadFields {
        space: AddressSpace::Global,
        width: AccessWidth::W16,
        cache: CachePolicy::Cg,
        pred: PREDICATE_TRUE,
        rd: 2,
        base: 1,
        ext: Extension::Sign,
        offset: 4,
    })?;
    let ld_skipped = load(LoadFields {
        space: AddressSpace::Global,
        width: AccessWidth::W32,
        cache: CachePolicy::Ca,
        pred: 0,
        rd: 2,
        base: 1,
        ext: Extension::Zero,
        offset: 99,
    })?;
    let ld_r0 = load(LoadFields {
        space: AddressSpace::Global,
        width: AccessWidth::W8,
        cache: CachePolicy::Cv,
        pred: PREDICATE_TRUE,
        rd: 0,
        base: 1,
        ext: Extension::Zero,
        offset: 4,
    })?;

    let s0 = runner.step(&set_base)?;
    assert_eq!(s0.writeback, Some(writeback(1, 0x1000)));
    assert_eq!(s0.memory, None);

    let s1 = runner.step(&ld_s16)?;
    assert_eq!(s1.writeback, Some(writeback(2, 0xffff_ffff_ffff_ff80)));
    assert_eq!(
        s1.memory,
        Some(MemoryAccess {
            op: MemoryOp::Read,
            space: AddressSpace::Global,
            address: 0x1004,
            width: AccessWidth::W16,
            value: 0xff80,
            cache: CachePolicy::Cg,
        })
    );

    let s2 = runner.step(&ld_skipped)?;
    assert_eq!(s2.writeback, None);
    assert_eq!(s2.memory, None);
    assert_eq!(runner.regs().read_gpr(2), 0xffff_ffff_ffff_ff80);

    let s3 = runner.step(&ld_r0)?;
    assert_eq!(s3.writeback, None);
    assert_eq!(
        s3.memory,
        Some(MemoryAccess {
            op: MemoryOp::Read,
            space: AddressSpace::Global,
            address: 0x1004,
            width: AccessWidth::W8,
            value: 0x80,
            cache: CachePolicy::Cv,
        })
    );
    assert_eq!(runner.regs().read_gpr(0), 0);

    Ok(())
}

#[test]
fn runner_executes_stores_and_reads_back_mutated_memory() -> TestResult {
    let mut memory = Memory::new();
    memory.load(AddressSpace::Global, 0x1000, &[0; 8])?;

    let mut runner = Runner::with_memory(memory);
    let set_base = add_imm(Type::U64, RoundingMode::None, false, 1, 0, 0x1000)?;
    let set_val =
        add_imm(Type::U64, RoundingMode::None, false, 2, 0, 0x1234_5678)?;
    let st_w16 = store(StoreFields {
        space: AddressSpace::Global,
        width: AccessWidth::W16,
        cache: CachePolicy::Wt,
        pred: PREDICATE_TRUE,
        base: 1,
        rs: 2,
        offset: 4,
    })?;
    let st_skipped = store(StoreFields {
        space: AddressSpace::Global,
        width: AccessWidth::W32,
        cache: CachePolicy::Wb,
        pred: 0,
        base: 1,
        rs: 2,
        offset: 99,
    })?;
    let ld_back = load(LoadFields {
        space: AddressSpace::Global,
        width: AccessWidth::W16,
        cache: CachePolicy::Ca,
        pred: PREDICATE_TRUE,
        rd: 3,
        base: 1,
        ext: Extension::Zero,
        offset: 4,
    })?;

    runner.step(&set_base)?;
    runner.step(&set_val)?;

    let s2 = runner.step(&st_w16)?;
    assert_eq!(s2.writeback, None);
    assert_eq!(
        s2.memory,
        Some(MemoryAccess {
            op: MemoryOp::Write,
            space: AddressSpace::Global,
            address: 0x1004,
            width: AccessWidth::W16,
            value: 0x5678,
            cache: CachePolicy::Wt,
        })
    );

    let s3 = runner.step(&st_skipped)?;
    assert_eq!(s3.writeback, None);
    assert_eq!(s3.memory, None);

    let s4 = runner.step(&ld_back)?;
    assert_eq!(s4.writeback, Some(writeback(3, 0x5678)));
    assert_eq!(
        runner
            .memory()
            .read_bytes(AddressSpace::Global, 0x1000, 8)?,
        vec![0x00, 0x00, 0x00, 0x00, 0x78, 0x56, 0x00, 0x00]
    );

    Ok(())
}

#[test]
fn failing_store_step_leaves_state_unchanged() -> TestResult {
    let mut memory = Memory::new();
    memory.load(AddressSpace::Global, 0x1000, &[0xaa, 0xbb, 0xcc])?;

    let mut runner = Runner::with_memory(memory.clone());
    let set_base = add_imm(Type::U64, RoundingMode::None, false, 1, 0, 0x1000)?;
    runner.step(&set_base)?;

    let bad_store = store(StoreFields {
        space: AddressSpace::Global,
        width: AccessWidth::W32,
        cache: CachePolicy::Wb,
        pred: PREDICATE_TRUE,
        base: 1,
        rs: 1,
        offset: 0,
    })?;

    let before_regs = runner.regs().clone();
    let error = match runner.step(&bad_store) {
        Ok(step) => {
            return Err(format!("step {} was accepted", step.step).into());
        }
        Err(error) => error,
    };

    assert_eq!(error.step, 1);
    assert_eq!(error.offset, 8);
    assert_eq!(runner.regs(), &before_regs);
    assert_eq!(runner.memory(), &memory);

    Ok(())
}
