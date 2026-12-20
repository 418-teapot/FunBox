mod cmp;
mod control;
mod float;
mod integer;
mod load;
mod store;

use isa::test_utils::{add, add_imm};
use isa::{RoundingMode, Type};

use crate::execute::{ExecuteError, execute};
use crate::memory::Memory;
use crate::regs::Regs;

/// Shorthand for a test that only reports an error.
type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn bool_never_adds() -> TestResult {
    // Neither form may fall through to the integer addition of this width.
    let roundings = [
        RoundingMode::None,
        RoundingMode::Rne,
        RoundingMode::Rtz,
        RoundingMode::Rdn,
        RoundingMode::Rup,
        RoundingMode::Rmm,
    ];

    for rounding in roundings {
        let mut regs = Regs::RESET;
        let mut reference = Regs::RESET;

        regs.write_gpr(1, 1);
        regs.write_gpr(2, 1);
        reference.write_gpr(1, 1);
        reference.write_gpr(2, 1);

        let register_form = add(Type::Bool, rounding, false, 3, 1, 2)?;
        let immediate_form =
            add_imm(Type::Bool, rounding, true, 3, 1, 0xffff_ffff)?;

        for (form, instruction) in
            [("add (rr)", register_form), ("add (ri)", immediate_form)]
        {
            assert_eq!(
                execute(&instruction, &mut regs, &mut Memory::new()),
                Err(ExecuteError::UnsupportedType(Type::Bool)),
                "{form} with {rounding:?} was accepted"
            );
            assert_eq!(
                regs, reference,
                "{form} with {rounding:?} changed a register"
            );
        }
    }

    Ok(())
}
