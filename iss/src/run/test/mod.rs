use super::{ProgramError, Runner, Step, Writeback};
use crate::execute::ExecuteError;
use crate::memory::{Memory, MemoryAccess, MemoryOp};
use crate::regs::Regs;
use isa::asm;
use isa::test_utils::{
    LoadFields, StoreFields, add, add_imm, br, exit, load, store,
};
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
            halted,
        } = runner.step(instruction)?;

        assert!(!halted, "step {index} unexpectedly halted");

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
        pred_inv: false,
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
        pred_inv: false,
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
        pred_inv: false,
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
        pred_inv: false,
        base: 1,
        rs: 2,
        offset: 4,
    })?;
    let st_skipped = store(StoreFields {
        space: AddressSpace::Global,
        width: AccessWidth::W32,
        cache: CachePolicy::Wb,
        pred: 0,
        pred_inv: false,
        base: 1,
        rs: 2,
        offset: 99,
    })?;
    let ld_back = load(LoadFields {
        space: AddressSpace::Global,
        width: AccessWidth::W16,
        cache: CachePolicy::Ca,
        pred: PREDICATE_TRUE,
        pred_inv: false,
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
        pred_inv: false,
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

#[test]
fn runner_step_handles_branch_pc_exit_halt_and_pc_bounds() -> TestResult {
    let mut runner = Runner::reset();
    assert!(!runner.is_halted());

    let jump_fwd = br(PREDICATE_TRUE, false, 3)?;
    let s0 = runner.step(&jump_fwd)?;
    assert_eq!((s0.step, s0.offset, s0.pc, s0.halted), (0, 0, 0, false));
    assert_eq!(runner.regs().read_pc(), 24);

    let jump_back = br(PREDICATE_TRUE, false, -1)?;
    let s1 = runner.step(&jump_back)?;
    assert_eq!((s1.step, s1.offset, s1.pc, s1.halted), (1, 24, 24, false));
    assert_eq!(runner.regs().read_pc(), 16);

    let underflow = br(PREDICATE_TRUE, false, -3)?;
    let before = runner.regs().clone();
    let err = match runner.step(&underflow) {
        Ok(step) => {
            return Err(
                format!("underflow step {} succeeded", step.step).into()
            );
        }
        Err(err) => err,
    };
    assert_eq!(
        err.source,
        ExecuteError::PcOverflow {
            pc: 16,
            offset: -24
        }
    );
    assert_eq!(runner.regs(), &before);
    assert!(!runner.is_halted());

    let halt_inst = exit()?;
    let s2 = runner.step(&halt_inst)?;
    assert_eq!((s2.step, s2.offset, s2.pc, s2.halted), (2, 16, 16, true));
    assert!(runner.is_halted());
    assert_eq!(runner.regs().read_pc(), 16);

    let add_inst = add_imm(Type::U64, RoundingMode::None, false, 1, 0, 1)?;
    let after_halt = match runner.step(&add_inst) {
        Ok(step) => {
            return Err(
                format!("step {} succeeded after halt", step.step).into()
            );
        }
        Err(err) => err,
    };
    assert_eq!(after_halt.source, ExecuteError::AlreadyHalted);
    assert_eq!(runner.regs().read_pc(), 16);
    assert_eq!(runner.regs().read_gpr(1), 0);

    Ok(())
}

#[test]
fn runner_run_executes_loop_to_exit_and_tracks_non_sequential_offsets()
-> TestResult {
    let source = "\
    r1 = add r0, 0x1 : u64
    r2 = add r0, 0x0 : u64
^loop:
    r2 = add r2, r1 : u64
    r1 = add r1, 0x1 : u64
    p0 = cmp.le r1, 0x4 : u64
    @p0 br ^loop
    @!p0 br ^done
    r2 = add r0, 0xdead : u64
^done:
    exit
";
    let program = asm::assemble(source)?;
    let mut runner = Runner::reset();
    let steps = runner.run(&program)?;

    assert!(runner.is_halted());
    assert_eq!(runner.regs().read_gpr(2), 10);
    assert_eq!(runner.regs().read_pc(), 64);

    let last = steps.last().ok_or("expected at least one step")?;
    assert!(last.halted);
    assert_eq!(last.pc, 64);
    assert_eq!(last.offset, 64);
    assert_ne!(last.offset, last.step * 8);

    for step in &steps {
        assert_eq!(u64::try_from(step.offset)?, step.pc);
    }

    Ok(())
}

#[test]
fn runner_run_rejects_empty_fallthrough_and_out_of_bounds_pc() -> TestResult {
    let mut empty_runner = Runner::reset();
    assert_eq!(
        empty_runner.run(&[]),
        Err(ProgramError::PcOutOfBounds {
            step: 0,
            pc: 0,
            program_bytes: 0,
        })
    );

    let no_exit = asm::assemble("r1 = add r0, 0x1 : u64\n")?;
    let mut fallthrough_runner = Runner::reset();
    assert_eq!(
        fallthrough_runner.run(&no_exit),
        Err(ProgramError::PcOutOfBounds {
            step: 1,
            pc: 8,
            program_bytes: 8,
        })
    );

    let oob_program = [br(PREDICATE_TRUE, false, 5)?, exit()?];
    let mut oob_runner = Runner::reset();
    assert_eq!(
        oob_runner.run(&oob_program),
        Err(ProgramError::PcOutOfBounds {
            step: 1,
            pc: 40,
            program_bytes: 16,
        })
    );

    Ok(())
}
