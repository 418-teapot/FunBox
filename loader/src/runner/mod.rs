//! FPGA execution driver and lockstep ISS comparator.

use std::fmt::Write as _;

use isa::bytecode::WIDTH as INSTR_BYTES;
use isa::{
    AccessWidth, AddressSpace, CachePolicy, Instruction, PREDICATE_TRUE, asm,
};
use iss::memory::{Memory, MemoryAccess, MemoryOp};
use iss::regs::{GPR_COUNT, PREDICATE_COUNT};
use iss::run::{Runner, Step, Writeback};

use crate::protocol::{Client, DmemReqEvent, PollEvent, RetireEvent};
use crate::transport::Transport;
use iss::trace::{TraceLine, hex};

#[cfg(test)]
mod test;

/// Result of running a program on the FPGA over UART.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RunResult {
    /// JSONL trace lines (`step` records followed by `final`).
    pub trace: Vec<TraceLine>,
    /// Final memory state after execution.
    pub memory: Memory,
    /// Total `CMD_POLL` exchanges performed.
    pub polls: usize,
}

/// Result of lockstep diffing the FPGA against `iss::run::Runner`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DiffResult {
    /// Total retired instructions verified.
    pub steps: usize,
    /// Total `CMD_POLL` exchanges performed.
    pub polls: usize,
    /// Final memory state after verification.
    pub memory: Memory,
    /// Final GPR state.
    pub regs: [u64; GPR_COUNT],
    /// Final predicate state.
    pub preds: [bool; PREDICATE_COUNT],
    /// Final PC.
    pub pc: u64,
}

struct ExecFinalState {
    pc: u64,
    regs: [u64; GPR_COUNT],
    preds: [bool; PREDICATE_COUNT],
    memory: Memory,
    polls: usize,
}

const fn reset_predicates() -> [bool; PREDICATE_COUNT] {
    let mut preds = [false; PREDICATE_COUNT];
    preds[PREDICATE_TRUE] = true;
    preds
}

fn retire_to_writeback(
    obs: RetireEvent,
    step: usize,
) -> Result<Option<Writeback>, String> {
    if obs.wb.valid && obs.pred_wb.valid {
        return Err(format!(
            "step {step}: simultaneous FPGA GPR (r{}) and predicate (p{}) writeback",
            obs.wb.addr, obs.pred_wb.addr
        ));
    }
    if obs.wb.valid {
        if obs.wb.addr >= GPR_COUNT {
            return Err(format!(
                "step {step}: invalid FPGA writeback register r{}",
                obs.wb.addr
            ));
        }
        return Ok(Some(Writeback::Gpr {
            register: obs.wb.addr,
            value: obs.wb.data,
        }));
    }
    if obs.pred_wb.valid {
        if obs.pred_wb.addr >= PREDICATE_COUNT
            || obs.pred_wb.addr == PREDICATE_TRUE
        {
            return Err(format!(
                "step {step}: invalid FPGA predicate writeback register p{}",
                obs.pred_wb.addr
            ));
        }
        return Ok(Some(Writeback::Predicate {
            register: obs.pred_wb.addr,
            value: obs.pred_wb.data,
        }));
    }
    Ok(None)
}

fn retire_to_memory_access(
    obs: RetireEvent,
    step: usize,
) -> Result<Option<MemoryAccess>, String> {
    if !obs.mem_valid {
        return Ok(None);
    }
    let op = if obs.mem_is_write {
        MemoryOp::Write
    } else {
        MemoryOp::Read
    };
    let space =
        AddressSpace::from_code(obs.mem_space_code).ok_or_else(|| {
            format!(
                "step {step}: invalid FPGA memSpace code {}",
                obs.mem_space_code
            )
        })?;
    let width =
        AccessWidth::from_code(obs.mem_width_code).ok_or_else(|| {
            format!(
                "step {step}: invalid FPGA memWidth code {}",
                obs.mem_width_code
            )
        })?;
    let cache =
        CachePolicy::from_code(obs.mem_cache_code).ok_or_else(|| {
            format!(
                "step {step}: invalid FPGA memCache code {}",
                obs.mem_cache_code
            )
        })?;

    Ok(Some(MemoryAccess {
        op,
        space,
        address: obs.mem_addr,
        width,
        value: obs.mem_value,
        cache,
    }))
}

fn handle_imem_req<T: Transport>(
    client: &mut Client<T>,
    instructions: &[Instruction],
    addr: u64,
) -> Result<(), String> {
    let instr_bytes = INSTR_BYTES as u64;
    if !addr.is_multiple_of(instr_bytes) {
        return Err(format!("unaligned imem fetch address 0x{}", hex(addr)));
    }
    let word_idx = usize::try_from(addr / instr_bytes).map_err(|_| {
        format!("imem fetch address 0x{} overflows usize", hex(addr))
    })?;
    let inst = instructions.get(word_idx).ok_or_else(|| {
        format!(
            "imem fetch address 0x{} out of range (program has {} instructions)",
            hex(addr),
            instructions.len()
        )
    })?;
    client.imem_resp(inst.word())
}

fn handle_dmem_req<T: Transport>(
    client: &mut Client<T>,
    memory: &mut Memory,
    req: DmemReqEvent,
) -> Result<(), String> {
    let space = AddressSpace::from_code(req.space_code)
        .ok_or_else(|| format!("invalid dmem space code {}", req.space_code))?;
    let width = AccessWidth::from_code(req.width_code)
        .ok_or_else(|| format!("invalid dmem width code {}", req.width_code))?;

    if req.is_write {
        memory
            .write(space, req.addr, width, req.wdata)
            .map_err(|error| format!("FPGA dmem write error: {error}"))?;
        client.dmem_resp(0)
    } else {
        let rdata = memory
            .read(space, req.addr, width)
            .map_err(|error| format!("FPGA dmem read error: {error}"))?;
        client.dmem_resp(rdata)
    }
}

const MAX_POLLS_PER_STEP: usize = 64;

fn execute_on_fpga<T: Transport, F>(
    client: &mut Client<T>,
    instructions: &[Instruction],
    mut memory: Memory,
    mut on_retire: F,
) -> Result<ExecFinalState, String>
where
    F: FnMut(usize, RetireEvent) -> Result<(), String>,
{
    let _version = client.ping()?;
    client.reset()?;

    let mut shadow_regs = [0_u64; GPR_COUNT];
    let mut shadow_preds = reset_predicates();
    let mut retired_count = 0_usize;
    let mut polls = 0_usize;
    let mut step_polls = 0_usize;

    let final_pc = loop {
        if step_polls >= MAX_POLLS_PER_STEP {
            return Err(format!(
                "timed out at step {retired_count} after {MAX_POLLS_PER_STEP} polls without retirement"
            ));
        }
        polls += 1;
        step_polls += 1;
        match client.poll()? {
            PollEvent::Busy => {}
            PollEvent::ImemReq { addr } => {
                handle_imem_req(client, instructions, addr)?;
            }
            PollEvent::DmemReq(req) => {
                handle_dmem_req(client, &mut memory, req)?;
            }
            PollEvent::Retire(obs) => {
                on_retire(retired_count, obs)?;
                if obs.wb.valid && obs.wb.addr != 0 && obs.wb.addr < GPR_COUNT {
                    shadow_regs[obs.wb.addr] = obs.wb.data;
                }
                if obs.pred_wb.valid
                    && obs.pred_wb.addr != PREDICATE_TRUE
                    && obs.pred_wb.addr < PREDICATE_COUNT
                {
                    shadow_preds[obs.pred_wb.addr] = obs.pred_wb.data;
                }
                retired_count += 1;
                step_polls = 0;
                if obs.halted {
                    break obs.pc;
                }
            }
        }
    };

    Ok(ExecFinalState {
        pc: final_pc,
        regs: shadow_regs,
        preds: shadow_preds,
        memory,
        polls,
    })
}

/// Runs `instructions` on the FPGA over `client` and returns its trace and final memory.
///
/// # Errors
///
/// Returns an error if UART communication fails, a memory access fails, an
/// invalid retirement field is observed, or the core fails to halt at `exit`.
pub fn run_program<T: Transport>(
    client: &mut Client<T>,
    instructions: &[Instruction],
    memory: Memory,
) -> Result<RunResult, String> {
    let mut trace = Vec::with_capacity(instructions.len() + 1);

    let final_state = execute_on_fpga(
        client,
        instructions,
        memory,
        |step, obs| {
            let inst = isa::decode(obs.word).map_err(|error| {
                format!(
                    "step {step}: invalid retired instruction word 0x{}: {error}",
                    hex(obs.word)
                )
            })?;
            let offset = usize::try_from(obs.pc).map_err(|_| {
                format!("step {step}: pc 0x{} overflows usize", hex(obs.pc))
            })?;
            let writeback = retire_to_writeback(obs, step)?;
            let mem_access = retire_to_memory_access(obs, step)?;
            trace.push(TraceLine::step(
                step, offset, obs.pc, &inst, writeback, mem_access,
            ));
            Ok(())
        },
    )?;

    trace.push(TraceLine::final_state(
        final_state.pc,
        &final_state.preds,
        &final_state.regs,
    ));

    Ok(RunResult {
        trace,
        memory: final_state.memory,
        polls: final_state.polls,
    })
}

fn format_mismatch_prefix(step: usize, pc: u64, inst: &Instruction) -> String {
    format!("step {step} (pc 0x{}, `{}`)", hex(pc), asm::text(inst))
}

fn compare_writeback(
    prefix: &str,
    obs: RetireEvent,
    exp: &Step,
) -> Result<(), String> {
    if obs.wb.valid && obs.pred_wb.valid {
        return Err(format!(
            "{prefix}: simultaneous GPR (r{}) and predicate (p{}) writeback on FPGA",
            obs.wb.addr, obs.pred_wb.addr
        ));
    }
    match exp.writeback {
        Some(Writeback::Gpr { register, value }) => {
            if obs.pred_wb.valid {
                return Err(format!(
                    "{prefix}: writeback kind mismatch: FPGA wrote p{} = {} != ISS r{register} = 0x{}",
                    obs.pred_wb.addr,
                    obs.pred_wb.data,
                    hex(value)
                ));
            }
            if !obs.wb.valid {
                return Err(format!(
                    "{prefix}: wbValid mismatch: FPGA=false != ISS=true (r{register} = 0x{})",
                    hex(value)
                ));
            }
            if obs.wb.addr != register {
                return Err(format!(
                    "{prefix}: wbAddr mismatch: FPGA=r{} != ISS=r{register}",
                    obs.wb.addr
                ));
            }
            if obs.wb.data != value {
                return Err(format!(
                    "{prefix}: wbData mismatch: FPGA=0x{} != ISS=0x{}",
                    hex(obs.wb.data),
                    hex(value)
                ));
            }
        }
        Some(Writeback::Predicate { register, value }) => {
            if obs.wb.valid {
                return Err(format!(
                    "{prefix}: writeback kind mismatch: FPGA wrote r{} = 0x{} != ISS p{register} = {value}",
                    obs.wb.addr,
                    hex(obs.wb.data)
                ));
            }
            if !obs.pred_wb.valid {
                return Err(format!(
                    "{prefix}: predWbValid mismatch: FPGA=false != ISS=true (p{register} = {value})"
                ));
            }
            if obs.pred_wb.addr != register {
                return Err(format!(
                    "{prefix}: predWbAddr mismatch: FPGA=p{} != ISS=p{register}",
                    obs.pred_wb.addr
                ));
            }
            if obs.pred_wb.data != value {
                return Err(format!(
                    "{prefix}: predWbData mismatch: FPGA={} != ISS={value}",
                    obs.pred_wb.data
                ));
            }
        }
        None => {
            if obs.wb.valid {
                return Err(format!(
                    "{prefix}: wbValid mismatch: FPGA=true (r{} = 0x{}) != ISS=false",
                    obs.wb.addr,
                    hex(obs.wb.data)
                ));
            }
            if obs.pred_wb.valid {
                return Err(format!(
                    "{prefix}: predWbValid mismatch: FPGA=true (p{} = {}) != ISS=false",
                    obs.pred_wb.addr, obs.pred_wb.data
                ));
            }
        }
    }
    Ok(())
}

fn compare_memory_access(
    prefix: &str,
    obs: RetireEvent,
    exp: &Step,
) -> Result<(), String> {
    match exp.memory {
        Some(m) => {
            if !obs.mem_valid {
                return Err(format!(
                    "{prefix}: memValid mismatch: FPGA=false != ISS=true"
                ));
            }
            let exp_is_write = m.op == MemoryOp::Write;
            if obs.mem_is_write != exp_is_write {
                return Err(format!(
                    "{prefix}: memIsWrite mismatch: FPGA={} != ISS={exp_is_write}",
                    obs.mem_is_write
                ));
            }
            if obs.mem_space_code != m.space.code() {
                return Err(format!(
                    "{prefix}: memSpace mismatch: FPGA={} != ISS={} ({})",
                    obs.mem_space_code,
                    m.space.code(),
                    m.space.name()
                ));
            }
            if obs.mem_addr != m.address {
                return Err(format!(
                    "{prefix}: memAddr mismatch: FPGA=0x{} != ISS=0x{}",
                    hex(obs.mem_addr),
                    hex(m.address)
                ));
            }
            if obs.mem_width_code != m.width.code() {
                return Err(format!(
                    "{prefix}: memWidth mismatch: FPGA={} != ISS={} ({}B)",
                    obs.mem_width_code,
                    m.width.code(),
                    m.width.bytes()
                ));
            }
            if obs.mem_value != m.value {
                return Err(format!(
                    "{prefix}: memValue mismatch: FPGA=0x{} != ISS=0x{}",
                    hex(obs.mem_value),
                    hex(m.value)
                ));
            }
            if obs.mem_cache_code != m.cache.code() {
                return Err(format!(
                    "{prefix}: memCache mismatch: FPGA={} != ISS={} ({})",
                    obs.mem_cache_code,
                    m.cache.code(),
                    m.cache.name()
                ));
            }
        }
        None => {
            if obs.mem_valid {
                return Err(format!(
                    "{prefix}: memValid mismatch: FPGA=true != ISS=false"
                ));
            }
        }
    }
    Ok(())
}

fn compare_step(
    step_idx: usize,
    obs: RetireEvent,
    exp: &Step,
) -> Result<(), String> {
    let prefix = format_mismatch_prefix(step_idx, exp.pc, &exp.instruction);

    if obs.pc != exp.pc {
        return Err(format!(
            "{prefix}: pc mismatch: FPGA=0x{} != ISS=0x{}",
            hex(obs.pc),
            hex(exp.pc)
        ));
    }
    if obs.word != exp.instruction.word() {
        return Err(format!(
            "{prefix}: word mismatch: FPGA=0x{} != ISS=0x{}",
            hex(obs.word),
            hex(exp.instruction.word())
        ));
    }
    if obs.halted != exp.halted {
        return Err(format!(
            "{prefix}: halted mismatch: FPGA={} != ISS={}",
            obs.halted, exp.halted
        ));
    }

    compare_writeback(&prefix, obs, exp)?;
    compare_memory_access(&prefix, obs, exp)?;
    Ok(())
}

/// Runs `instructions` on the FPGA in lockstep against `iss::run::Runner`.
///
/// # Errors
///
/// Returns an error immediately on any architectural or memory mismatch or
/// UART transport/protocol failure.
pub fn diff_program<T: Transport>(
    client: &mut Client<T>,
    instructions: &[Instruction],
    memory: Memory,
) -> Result<DiffResult, String> {
    let mut runner = Runner::with_memory(memory.clone());
    let mut steps = 0_usize;

    let final_state = execute_on_fpga(
        client,
        instructions,
        memory,
        |step_idx, obs| {
            let pc = runner.regs().read_pc();
            let instr_bytes = INSTR_BYTES as u64;
            if !pc.is_multiple_of(instr_bytes) {
                return Err(format!(
                    "step {step_idx}: unaligned ISS pc 0x{}",
                    hex(pc)
                ));
            }
            let word_idx = usize::try_from(pc / instr_bytes).map_err(|_| {
                format!("step {step_idx}: ISS pc 0x{} overflows usize", hex(pc))
            })?;
            let inst = instructions.get(word_idx).ok_or_else(|| {
                format!(
                    "step {step_idx}: ISS pc 0x{} out of range (program has {} instructions)",
                    hex(pc),
                    instructions.len()
                )
            })?;
            let exp = runner.step(inst).map_err(|error| {
                format!("ISS execution failed at step {step_idx}: {error}")
            })?;
            compare_step(step_idx, obs, &exp)?;
            steps += 1;
            Ok(())
        },
    )?;

    if !runner.is_halted() {
        return Err("FPGA halted before ISS executed exit".to_owned());
    }

    let iss_pc = runner.regs().read_pc();
    if final_state.pc != iss_pc {
        return Err(format!(
            "final pc mismatch: FPGA=0x{} != ISS=0x{}",
            hex(final_state.pc),
            hex(iss_pc)
        ));
    }

    let mut reg_mismatches = String::new();
    for index in 0..GPR_COUNT {
        let fpga_val = final_state.regs[index];
        let iss_val = runner.regs().read_gpr(index);
        if fpga_val != iss_val {
            let _ = writeln!(
                reg_mismatches,
                "final r{index} mismatch: FPGA=0x{} != ISS=0x{}",
                hex(fpga_val),
                hex(iss_val)
            );
        }
    }
    if !reg_mismatches.is_empty() {
        return Err(reg_mismatches.trim_end().to_owned());
    }

    for index in 0..PREDICATE_COUNT {
        let fpga_val = final_state.preds[index];
        let iss_val = runner.regs().read_predicate(index);
        if fpga_val != iss_val {
            return Err(format!(
                "final p{index} mismatch: FPGA={fpga_val} != ISS={iss_val}"
            ));
        }
    }

    if final_state.memory != *runner.memory() {
        return Err("final memory state mismatch: FPGA != ISS".to_owned());
    }

    Ok(DiffResult {
        steps,
        polls: final_state.polls,
        memory: final_state.memory,
        regs: final_state.regs,
        preds: final_state.preds,
        pc: final_state.pc,
    })
}
