use isa::asm;
use iss::run::{Step, Writeback};

use super::{RetireObserved, compare_step, default_max_cycles};

mod float;

#[test]
fn default_max_cycles_saturates_on_extreme_delay() {
    assert_eq!(default_max_cycles(1, usize::MAX), usize::MAX);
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
    };
    let bad_obs = RetireObserved {
        pc: 0,
        word: inst.word(),
        wb_valid: true,
        wb_addr: 1,
        wb_data: 99,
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
}
