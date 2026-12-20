use isa::asm;
use iss::memory::Memory;
use iss::run::{Step, Writeback};

use super::{
    GprObserved, PredObserved, RetireObserved, SimConfig, compare_step,
    diff_program, max_stall_cycles,
};

mod float;

#[test]
fn max_stall_cycles_saturates_on_extreme_delay() {
    assert_eq!(max_stall_cycles(usize::MAX), usize::MAX);
}

#[test]
fn compare_step_reports_clear_diagnostics_on_mismatch() {
    let inst = asm::assemble("r1 = add r0, 0x5 : u64\n")
        .unwrap_or_else(|e| unreachable!("valid asm: {e}"))[0];
    let exp = Step {
        step: 0,
        offset: 0,
        pc: 0,
        instruction: inst,
        writeback: Some(Writeback::Gpr {
            register: 1,
            value: 5,
        }),
        memory: None,
        halted: false,
    };
    let bad_obs = RetireObserved {
        pc: 0,
        word: inst.word(),
        wb: GprObserved {
            valid: true,
            addr: 1,
            data: 99,
        },
        halted: false,
        pred_wb: PredObserved {
            valid: false,
            addr: 0,
            data: false,
        },
        mem_valid: false,
        mem_is_write: false,
        mem_space_code: 0,
        mem_addr: 0,
        mem_width_code: 0,
        mem_value: 0,
        mem_cache_code: 0,
    };

    let err = compare_step(0, 5, bad_obs, &exp);
    assert!(err.is_err());
    let msg = err.err().unwrap_or_default();
    assert!(msg.contains("step 0"));
    assert!(msg.contains("cycle 5"));
    assert!(msg.contains("r1 = add r0, 0x00000005 : u64"));
    assert!(msg.contains("wbData mismatch"));

    let bad_halt = RetireObserved {
        wb: GprObserved {
            valid: true,
            addr: 1,
            data: 5,
        },
        halted: true,
        ..bad_obs
    };
    let halt_msg = compare_step(0, 5, bad_halt, &exp).err().unwrap_or_default();
    assert!(
        halt_msg.contains("halted mismatch"),
        "unexpected err: {halt_msg}"
    );
}

#[test]
fn compare_step_and_to_writeback_handle_predicate_writebacks_and_mismatches() {
    let inst = asm::assemble("p2 = cmp.lt r1, 0x5 : s64\n")
        .unwrap_or_else(|e| unreachable!("valid asm: {e}"))[0];
    let exp = Step {
        step: 1,
        offset: 8,
        pc: 8,
        instruction: inst,
        writeback: Some(Writeback::Predicate {
            register: 2,
            value: true,
        }),
        memory: None,
        halted: false,
    };
    let good_obs = RetireObserved {
        pc: 8,
        word: inst.word(),
        wb: GprObserved {
            valid: false,
            addr: 0,
            data: 0,
        },
        halted: false,
        pred_wb: PredObserved {
            valid: true,
            addr: 2,
            data: true,
        },
        mem_valid: false,
        mem_is_write: false,
        mem_space_code: 0,
        mem_addr: 0,
        mem_width_code: 0,
        mem_value: 0,
        mem_cache_code: 0,
    };
    assert!(compare_step(1, 10, good_obs, &exp).is_ok());
    assert_eq!(
        good_obs.to_writeback(1),
        Ok(Some(Writeback::Predicate {
            register: 2,
            value: true,
        }))
    );

    for (pred_wb, expected_err) in [
        (
            PredObserved {
                valid: false,
                ..good_obs.pred_wb
            },
            "predWbValid mismatch",
        ),
        (
            PredObserved {
                addr: 4,
                ..good_obs.pred_wb
            },
            "predWbAddr mismatch",
        ),
        (
            PredObserved {
                data: false,
                ..good_obs.pred_wb
            },
            "predWbData mismatch",
        ),
    ] {
        let bad = RetireObserved {
            pred_wb,
            ..good_obs
        };
        let err = compare_step(1, 10, bad, &exp).err().unwrap_or_default();
        assert!(err.contains(expected_err), "unexpected err: {err}");
    }

    let both_wb = RetireObserved {
        wb: GprObserved {
            valid: true,
            addr: 1,
            data: 42,
        },
        ..good_obs
    };
    assert!(both_wb.to_writeback(1).is_err());
    assert!(compare_step(1, 10, both_wb, &exp).is_err());

    let bad_pt = RetireObserved {
        pred_wb: PredObserved {
            addr: isa::PREDICATE_TRUE,
            ..good_obs.pred_wb
        },
        ..good_obs
    };
    assert!(bad_pt.to_writeback(1).is_err());
}

#[test]
fn diff_rejects_fallthrough_without_exit() -> Result<(), String> {
    let no_exit =
        asm::assemble("r1 = add r0, 0x1 : u64\n").map_err(|e| e.to_string())?;
    let fall_err = diff_program(&no_exit, Memory::new(), &SimConfig::default())
        .err()
        .unwrap_or_default();
    assert!(
        fall_err.contains("out of bounds"),
        "unexpected fallthrough err: {fall_err}"
    );

    Ok(())
}
