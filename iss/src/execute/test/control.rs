use super::TestResult;
use crate::execute::{ControlFlow, Effect, execute};
use crate::memory::Memory;
use crate::regs::Regs;
use isa::PREDICATE_TRUE;
use isa::test_utils::{br, exit};

#[test]
fn br_evaluates_predicate_and_negation_for_control_flow() -> TestResult {
    let mut regs = Regs::RESET;
    regs.write_predicate(0, false);
    regs.write_predicate(1, true);
    let mut memory = Memory::new();

    let cases = [
        (PREDICATE_TRUE, false, 3, ControlFlow::Branch(3)),
        (PREDICATE_TRUE, true, 5, ControlFlow::Next),
        (0, false, -2, ControlFlow::Next),
        (1, false, -2, ControlFlow::Branch(-2)),
        (0, true, 7, ControlFlow::Branch(7)),
        (1, true, 7, ControlFlow::Next),
    ];

    for (pred, pred_inv, offset, expected_control) in cases {
        assert_eq!(
            execute(&br(pred, pred_inv, offset)?, &mut regs, &mut memory)?,
            Effect {
                writeback: None,
                memory: None,
                control: expected_control,
            }
        );
    }

    Ok(())
}

#[test]
fn exit_produces_halt_without_mutating_state() -> TestResult {
    let mut regs = Regs::RESET;
    regs.write_gpr(1, 0x1234);
    regs.write_pc(0x28);
    let reference = regs.clone();
    let mut memory = Memory::new();

    assert_eq!(
        execute(&exit()?, &mut regs, &mut memory)?,
        Effect {
            writeback: None,
            memory: None,
            control: ControlFlow::Halt,
        }
    );
    assert_eq!(regs, reference);

    Ok(())
}
