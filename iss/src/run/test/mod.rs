use super::{Runner, Step, Writeback};
use crate::execute::ExecuteError;
use crate::regs::Regs;
use isa::test_utils::{add, addi};
use isa::{RoundingMode, Type};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn writeback(register: usize, value: u64) -> Writeback {
    Writeback { register, value }
}

#[test]
fn program_steps_record_every_writeback() -> TestResult {
    let program = [
        // A write to `r0` is discarded and records nothing.
        addi(Type::U64, RoundingMode::None, false, 0, 0, 5)?,
        // A write of the value already held still records the write.
        addi(Type::U64, RoundingMode::None, false, 1, 0, 0)?,
        addi(Type::U64, RoundingMode::None, false, 1, 1, 3)?,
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
    let good = addi(Type::U64, RoundingMode::None, false, 1, 0, 1)?;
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
