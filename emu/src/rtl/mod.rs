//! Verilator `Core` runtime driver, lockstep comparator, and trace runner.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use isa::bytecode::WIDTH as INSTR_BYTES;
use isa::{
    AccessWidth, AddressSpace, CachePolicy, Instruction, PREDICATE_TRUE, asm,
};
use iss::memory::{Memory, MemoryAccess, MemoryOp};
use iss::regs::{GPR_COUNT, PREDICATE_COUNT};
use iss::run::{Runner, Step, Writeback};
use marlin::verilator::tracing::{TraceFile, Waveform};
use marlin::verilator::{
    AsDynamicVerilatedModel, CxxStandard, VerilatedModelConfig,
    VerilatorRuntime, VerilatorRuntimeOptions,
};
use marlin::verilog::prelude::{AsVerilatedModel, OpenTrace};

use iss::trace::{TraceLine, hex};

#[cfg(test)]
mod test;

mod model {
    use marlin::verilog::prelude::*;

    #[verilog(src = "../out/funbox/coreVerilog.dest/Core.sv", name = "Core")]
    pub struct Core;
}

/// Configuration for running the Verilated `Core`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SimConfig {
    /// Handshake/response delay in cycles applied to `imem` and `dmem`.
    pub delay: usize,
    /// Optional explicit cycle limit.
    pub max_cycles: Option<usize>,
    /// Optional VCD waveform output path.
    pub vcd: Option<PathBuf>,
}

/// Result of running a program on the Verilated `Core`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RunResult {
    /// JSONL trace lines (`step` records followed by `final`).
    pub trace: Vec<TraceLine>,
    /// Final memory state after execution.
    pub memory: Memory,
    /// Total simulated clock cycles.
    pub cycles: usize,
}

/// Result of lockstep diffing `Core` against `iss::run::Runner`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DiffResult {
    /// Total retired instructions verified.
    pub steps: usize,
    /// Total simulated clock cycles.
    pub cycles: usize,
    /// Final memory state after verification.
    pub memory: Memory,
    /// Final GPR state.
    pub regs: [u64; GPR_COUNT],
    /// Final predicate state.
    pub preds: [bool; PREDICATE_COUNT],
    /// Final PC.
    pub pc: u64,
}

/// Returns the path to `Core.sv` used by this build.
#[must_use]
pub fn core_sv_path() -> &'static Path {
    Path::new(model::Core::source_path())
}

struct VcdSession<'ctx> {
    file: Option<TraceFile<'ctx>>,
    timestamp: u64,
}

impl<'ctx> VcdSession<'ctx> {
    const fn disabled() -> Self {
        Self {
            file: None,
            timestamp: 0,
        }
    }

    fn open(core: &mut model::Core<'ctx>, path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|error| {
                format!(
                    "cannot create parent directory for {}: {error}",
                    path.display()
                )
            })?;
        }
        Ok(Self {
            file: Some(core.open_trace(path)),
            timestamp: 0,
        })
    }

    fn dump(&mut self) {
        if let Some(file) = &mut self.file {
            file.dump(self.timestamp);
            self.timestamp += 1;
        }
    }

    fn close(mut self) {
        if let Some(mut file) = self.file.take() {
            file.flush();
            file.close();
        }
    }
}

impl Drop for VcdSession<'_> {
    fn drop(&mut self) {
        if let Some(mut file) = self.file.take() {
            file.flush();
            file.close();
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct GprObserved {
    valid: bool,
    addr: usize,
    data: u64,
}

#[derive(Clone, Copy, Debug)]
struct PredObserved {
    valid: bool,
    addr: usize,
    data: bool,
}

#[derive(Clone, Copy, Debug)]
struct RetireObserved {
    pc: u64,
    word: u64,
    wb: GprObserved,
    halted: bool,
    pred_wb: PredObserved,
    mem_valid: bool,
    mem_is_write: bool,
    mem_space_code: u64,
    mem_addr: u64,
    mem_width_code: u64,
    mem_value: u64,
    mem_cache_code: u64,
}

impl RetireObserved {
    fn sample(core: &model::Core<'_>) -> Self {
        Self {
            pc: core.io_retire_pc,
            word: core.io_retire_word,
            wb: GprObserved {
                valid: core.io_retire_wbValid != 0,
                addr: usize::from(core.io_retire_wbAddr),
                data: core.io_retire_wbData,
            },
            halted: core.io_retire_halted != 0,
            pred_wb: PredObserved {
                valid: core.io_retire_predWbValid != 0,
                addr: usize::from(core.io_retire_predWbAddr),
                data: core.io_retire_predWbData != 0,
            },
            mem_valid: core.io_retire_memValid != 0,
            mem_is_write: core.io_retire_memIsWrite != 0,
            mem_space_code: u64::from(core.io_retire_memSpace),
            mem_addr: core.io_retire_memAddr,
            mem_width_code: u64::from(core.io_retire_memWidth),
            mem_value: core.io_retire_memValue,
            mem_cache_code: u64::from(core.io_retire_memCache),
        }
    }

    fn to_writeback(self, step: usize) -> Result<Option<Writeback>, String> {
        if self.wb.valid && self.pred_wb.valid {
            return Err(format!(
                "step {step}: simultaneous RTL GPR (r{}) and predicate (p{}) writeback",
                self.wb.addr, self.pred_wb.addr
            ));
        }
        if self.wb.valid {
            if self.wb.addr >= GPR_COUNT {
                return Err(format!(
                    "step {step}: invalid RTL writeback register r{}",
                    self.wb.addr
                ));
            }
            return Ok(Some(Writeback::Gpr {
                register: self.wb.addr,
                value: self.wb.data,
            }));
        }
        if self.pred_wb.valid {
            if self.pred_wb.addr >= PREDICATE_COUNT
                || self.pred_wb.addr == PREDICATE_TRUE
            {
                return Err(format!(
                    "step {step}: invalid RTL predicate writeback register p{}",
                    self.pred_wb.addr
                ));
            }
            return Ok(Some(Writeback::Predicate {
                register: self.pred_wb.addr,
                value: self.pred_wb.data,
            }));
        }
        Ok(None)
    }

    fn to_memory_access(
        self,
        step: usize,
    ) -> Result<Option<MemoryAccess>, String> {
        if !self.mem_valid {
            return Ok(None);
        }
        let op = if self.mem_is_write {
            MemoryOp::Write
        } else {
            MemoryOp::Read
        };
        let space =
            AddressSpace::from_code(self.mem_space_code).ok_or_else(|| {
                format!(
                    "step {step}: invalid RTL memSpace code {}",
                    self.mem_space_code
                )
            })?;
        let width =
            AccessWidth::from_code(self.mem_width_code).ok_or_else(|| {
                format!(
                    "step {step}: invalid RTL memWidth code {}",
                    self.mem_width_code
                )
            })?;
        let cache =
            CachePolicy::from_code(self.mem_cache_code).ok_or_else(|| {
                format!(
                    "step {step}: invalid RTL memCache code {}",
                    self.mem_cache_code
                )
            })?;

        Ok(Some(MemoryAccess {
            op,
            space,
            address: self.mem_addr,
            width,
            value: self.mem_value,
            cache,
        }))
    }
}

struct SimFinalState {
    pc: u64,
    regs: [u64; GPR_COUNT],
    preds: [bool; PREDICATE_COUNT],
    memory: Memory,
    cycles: usize,
}

fn cache_directory() -> PathBuf {
    if let Some(dir) = std::env::var_os("FUN_EMU_CACHE_DIR") {
        return PathBuf::from(dir);
    }

    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .unwrap_or(manifest_dir)
        .join("out")
        .join("emu")
        .join("verilator")
}

const fn reset_predicates() -> [bool; PREDICATE_COUNT] {
    let mut preds = [false; PREDICATE_COUNT];
    preds[PREDICATE_TRUE] = true;
    preds
}

fn tick_cycle(core: &mut model::Core<'_>, vcd: &mut VcdSession<'_>) {
    core.clock = 0;
    core.eval();
    vcd.dump();

    core.clock = 1;
    core.eval();
    vcd.dump();

    core.clock = 0;
    core.eval();
    vcd.dump();
}

fn reset_core(core: &mut model::Core<'_>, vcd: &mut VcdSession<'_>) {
    core.io_imem_req_ready = 0;
    core.io_imem_resp_valid = 0;
    core.io_imem_resp_bits = 0;
    core.io_dmem_req_ready = 0;
    core.io_dmem_resp_valid = 0;
    core.io_dmem_resp_bits_rdata = 0;
    core.reset = 1;
    tick_cycle(core, vcd);
    core.reset = 0;
    core.eval();
    vcd.dump();
    // Wait for RegFile reset scrub to finish so Core enters sFetch cleanly.
    for _ in 0..GPR_COUNT {
        if core.io_imem_req_valid != 0 {
            break;
        }
        tick_cycle(core, vcd);
    }
}

struct ChannelState {
    delay: usize,
    req_wait: usize,
    resp_pending: bool,
    resp_wait: usize,
    pending_data: u64,
}

impl ChannelState {
    const fn new(delay: usize) -> Self {
        Self {
            delay,
            req_wait: delay,
            resp_pending: false,
            resp_wait: 0,
            pending_data: 0,
        }
    }

    const fn next_response(&mut self) -> Option<u64> {
        if !self.resp_pending {
            return None;
        }
        if self.resp_wait > 0 {
            self.resp_wait -= 1;
            None
        } else {
            self.resp_pending = false;
            Some(self.pending_data)
        }
    }

    fn try_accept_request<F>(&mut self, accept: F) -> Result<bool, String>
    where
        F: FnOnce() -> Result<Option<u64>, String>,
    {
        if self.req_wait > 0 {
            self.req_wait -= 1;
            return Ok(false);
        }
        let Some(data) = accept()? else {
            return Ok(false);
        };
        self.pending_data = data;
        self.req_wait = self.delay;
        Ok(true)
    }

    const fn finish_cycle(&mut self, fired: bool) {
        if fired {
            self.resp_pending = true;
            self.resp_wait = self.delay;
        }
    }
}

fn drive_imem(
    core: &mut model::Core<'_>,
    imem: &mut ChannelState,
    instructions: &[Instruction],
    cycle: usize,
) -> Result<bool, String> {
    let resp = imem.next_response();
    match resp {
        Some(word) => {
            core.io_imem_resp_valid = 1;
            core.io_imem_resp_bits = word;
        }
        None => {
            core.io_imem_resp_valid = 0;
        }
    }

    if core.io_imem_req_valid == 0 || resp.is_some() {
        core.io_imem_req_ready = 0;
        return Ok(false);
    }

    let addr = core.io_imem_req_bits_addr;
    if !addr.is_multiple_of(INSTR_BYTES as u64) {
        return Err(format!(
            "cycle {cycle}: unaligned imem fetch address 0x{addr:016x}"
        ));
    }
    let word_idx = usize::try_from(addr / (INSTR_BYTES as u64)).map_err(|_| {
        format!("cycle {cycle}: imem fetch address 0x{addr:016x} overflows usize")
    })?;

    let Some(inst) = instructions.get(word_idx) else {
        return Err(format!(
            "cycle {cycle}: imem fetch address 0x{} out of bounds (program size {} bytes, missing `exit`?)",
            hex(addr),
            instructions.len().saturating_mul(INSTR_BYTES)
        ));
    };
    let fired = imem.try_accept_request(|| Ok(Some(inst.word())))?;
    core.io_imem_req_ready = u8::from(fired);
    Ok(fired)
}

fn drive_dmem(
    core: &mut model::Core<'_>,
    dmem: &mut ChannelState,
    memory: &mut Memory,
    cycle: usize,
) -> Result<bool, String> {
    let resp = dmem.next_response();
    match resp {
        Some(rdata) => {
            core.io_dmem_resp_valid = 1;
            core.io_dmem_resp_bits_rdata = rdata;
        }
        None => {
            core.io_dmem_resp_valid = 0;
        }
    }

    if core.io_dmem_req_valid == 0 || resp.is_some() {
        core.io_dmem_req_ready = 0;
        return Ok(false);
    }

    let is_write = core.io_dmem_req_bits_isWrite != 0;
    let space_code = u64::from(core.io_dmem_req_bits_space);
    let space = AddressSpace::from_code(space_code).ok_or_else(|| {
        format!("cycle {cycle}: invalid dmem space code {space_code}")
    })?;
    let width_code = u64::from(core.io_dmem_req_bits_accessWidth);
    let width = AccessWidth::from_code(width_code).ok_or_else(|| {
        format!("cycle {cycle}: invalid dmem width code {width_code}")
    })?;
    let addr = core.io_dmem_req_bits_addr;
    let wdata = core.io_dmem_req_bits_wdata;

    let fired = dmem.try_accept_request(|| {
        if is_write {
            memory.write(space, addr, width, wdata).map_err(|error| {
                format!("cycle {cycle}: RTL dmem write error: {error}")
            })?;
            Ok(Some(0))
        } else {
            let rdata = memory.read(space, addr, width).map_err(|error| {
                format!("cycle {cycle}: RTL dmem read error: {error}")
            })?;
            Ok(Some(rdata))
        }
    })?;
    core.io_dmem_req_ready = u8::from(fired);
    Ok(fired)
}

const fn max_stall_cycles(delay: usize) -> usize {
    delay.saturating_mul(4).saturating_add(1024)
}

fn collect_core_sources(
    core_sv: &Path,
) -> Result<(Vec<PathBuf>, PathBuf), String> {
    if !core_sv.is_file() {
        return Err(format!(
            "missing {}; run 'make funbox-core' first",
            core_sv.display()
        ));
    }

    let core_dir = core_sv
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();

    let filelist = core_dir.join("filelist.f");
    if filelist.is_file() {
        let content = fs::read_to_string(&filelist).map_err(|error| {
            format!("cannot read {}: {error}", filelist.display())
        })?;
        let mut sources = Vec::new();
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty()
                || trimmed.starts_with('#')
                || trimmed.starts_with("//")
            {
                continue;
            }
            sources.push(core_dir.join(trimmed));
        }
        if !sources.is_empty() {
            return Ok((sources, core_dir));
        }
    }

    let entries = fs::read_dir(&core_dir).map_err(|error| {
        format!("cannot read RTL directory {}: {error}", core_dir.display())
    })?;

    let mut sources = Vec::new();
    for entry in entries {
        let path = entry
            .map_err(|error| {
                format!(
                    "cannot read entry in RTL directory {}: {error}",
                    core_dir.display()
                )
            })?
            .path();
        if path.is_file()
            && path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| matches!(ext, "sv" | "v"))
        {
            sources.push(path);
        }
    }
    sources.sort();
    Ok((sources, core_dir))
}

fn simulate_core<F>(
    instructions: &[Instruction],
    mut memory: Memory,
    config: &SimConfig,
    mut on_retire: F,
) -> Result<SimFinalState, String>
where
    F: FnMut(usize, usize, RetireObserved) -> Result<(), String>,
{
    let core_sv = core_sv_path();
    let (sources, core_dir) = collect_core_sources(core_sv)?;

    let cache_dir = cache_directory();
    let runtime = VerilatorRuntime::new2(
        &cache_dir,
        &sources,
        &[&core_dir],
        [],
        VerilatorRuntimeOptions::default(),
    )
    .map_err(|error| format!("failed to create Verilator runtime: {error}"))?;

    let mut model_cfg =
        VerilatedModelConfig::default().cxx_standard(Some(CxxStandard::Cxx20));
    if config.vcd.is_some() {
        model_cfg = model_cfg.enable_tracing(Some(Waveform::Vcd));
    }

    let mut core = runtime
        .create_model::<model::Core<'_>>(&model_cfg)
        .map_err(|error| format!("failed to instantiate RTL Core: {error}"))?;

    let mut vcd = match &config.vcd {
        Some(path) => VcdSession::open(&mut core, path)?,
        None => VcdSession::disabled(),
    };

    reset_core(&mut core, &mut vcd);

    let mut imem = ChannelState::new(config.delay);
    let mut dmem = ChannelState::new(config.delay);
    let mut shadow_regs = [0_u64; GPR_COUNT];
    let mut shadow_preds = reset_predicates();
    let mut retired_count = 0_usize;
    let mut cycles = 0_usize;
    let mut stall_cycles = 0_usize;
    let stall_limit = max_stall_cycles(config.delay);

    let final_pc = loop {
        if let Some(limit) = config.max_cycles
            && cycles >= limit
        {
            return Err(format!(
                "simulation exceeded max-cycles limit ({limit}) after retiring {retired_count} instructions"
            ));
        }
        if config.max_cycles.is_none() && stall_cycles >= stall_limit {
            return Err(format!(
                "simulation stalled for {stall_cycles} cycles without retiring an instruction at step {retired_count}"
            ));
        }

        if core.io_retire_valid != 0 {
            let observed = RetireObserved::sample(&core);
            on_retire(retired_count, cycles, observed)?;
            if observed.wb.valid
                && observed.wb.addr != 0
                && observed.wb.addr < GPR_COUNT
            {
                shadow_regs[observed.wb.addr] = observed.wb.data;
            }
            if observed.pred_wb.valid
                && observed.pred_wb.addr != PREDICATE_TRUE
                && observed.pred_wb.addr < PREDICATE_COUNT
            {
                shadow_preds[observed.pred_wb.addr] = observed.pred_wb.data;
            }
            retired_count += 1;
            stall_cycles = 0;
            if observed.halted {
                core.io_imem_req_ready = 0;
                core.io_imem_resp_valid = 0;
                core.io_dmem_req_ready = 0;
                core.io_dmem_resp_valid = 0;
                tick_cycle(&mut core, &mut vcd);
                cycles += 1;
                break observed.pc;
            }
        }

        let imem_fired =
            drive_imem(&mut core, &mut imem, instructions, cycles)?;
        let dmem_fired = drive_dmem(&mut core, &mut dmem, &mut memory, cycles)?;

        tick_cycle(&mut core, &mut vcd);
        cycles += 1;
        stall_cycles += 1;

        imem.finish_cycle(imem_fired);
        dmem.finish_cycle(dmem_fired);
    };

    if core.io_imem_req_valid != 0 {
        return Err(format!(
            "cycle {cycles}: core did not enter sHalted after exit"
        ));
    }

    vcd.close();

    Ok(SimFinalState {
        pc: final_pc,
        regs: shadow_regs,
        preds: shadow_preds,
        memory,
        cycles,
    })
}

/// Runs `instructions` on the Verilated `Core` and returns its trace and final memory.
///
/// # Errors
///
/// Returns an error if `Core.sv` is missing, Verilator fails, memory access or
/// instruction fetch fails (e.g. out-of-bounds PC / missing `exit`), an invalid
/// retirement field is observed, an instruction stalls, or `max_cycles` is
/// exceeded.
pub fn run_program(
    instructions: &[Instruction],
    memory: Memory,
    config: &SimConfig,
) -> Result<RunResult, String> {
    let mut trace = Vec::with_capacity(instructions.len() + 1);

    let final_state = simulate_core(
        instructions,
        memory,
        config,
        |step, _cycle, obs| {
            let inst = isa::decode(obs.word).map_err(|error| {
                format!(
                    "step {step}: invalid retired instruction word 0x{}: {error}",
                    hex(obs.word)
                )
            })?;
            let offset = usize::try_from(obs.pc).map_err(|_| {
                format!("step {step}: pc 0x{} overflows usize", hex(obs.pc))
            })?;
            let writeback = obs.to_writeback(step)?;
            let mem_access = obs.to_memory_access(step)?;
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
        cycles: final_state.cycles,
    })
}

fn format_mismatch_prefix(
    step: usize,
    cycle: usize,
    pc: u64,
    inst: &Instruction,
) -> String {
    format!(
        "step {step} (cycle {cycle}, pc 0x{}, `{}`)",
        hex(pc),
        asm::text(inst)
    )
}

fn compare_writeback(
    prefix: &str,
    obs: RetireObserved,
    exp: &Step,
) -> Result<(), String> {
    if obs.wb.valid && obs.pred_wb.valid {
        return Err(format!(
            "{prefix}: simultaneous GPR (r{}) and predicate (p{}) writeback on RTL",
            obs.wb.addr, obs.pred_wb.addr
        ));
    }
    match exp.writeback {
        Some(Writeback::Gpr { register, value }) => {
            if obs.pred_wb.valid {
                return Err(format!(
                    "{prefix}: writeback kind mismatch: RTL wrote p{} = {} != ISS r{register} = 0x{}",
                    obs.pred_wb.addr,
                    obs.pred_wb.data,
                    hex(value)
                ));
            }
            if !obs.wb.valid {
                return Err(format!(
                    "{prefix}: wbValid mismatch: RTL=false != ISS=true (r{register} = 0x{})",
                    hex(value)
                ));
            }
            if obs.wb.addr != register {
                return Err(format!(
                    "{prefix}: wbAddr mismatch: RTL=r{} != ISS=r{register}",
                    obs.wb.addr
                ));
            }
            if obs.wb.data != value {
                return Err(format!(
                    "{prefix}: wbData mismatch: RTL=0x{} != ISS=0x{}",
                    hex(obs.wb.data),
                    hex(value)
                ));
            }
        }
        Some(Writeback::Predicate { register, value }) => {
            if obs.wb.valid {
                return Err(format!(
                    "{prefix}: writeback kind mismatch: RTL wrote r{} = 0x{} != ISS p{register} = {value}",
                    obs.wb.addr,
                    hex(obs.wb.data)
                ));
            }
            if !obs.pred_wb.valid {
                return Err(format!(
                    "{prefix}: predWbValid mismatch: RTL=false != ISS=true (p{register} = {value})"
                ));
            }
            if obs.pred_wb.addr != register {
                return Err(format!(
                    "{prefix}: predWbAddr mismatch: RTL=p{} != ISS=p{register}",
                    obs.pred_wb.addr
                ));
            }
            if obs.pred_wb.data != value {
                return Err(format!(
                    "{prefix}: predWbData mismatch: RTL={} != ISS={value}",
                    obs.pred_wb.data
                ));
            }
        }
        None => {
            if obs.wb.valid {
                return Err(format!(
                    "{prefix}: wbValid mismatch: RTL=true (r{} = 0x{}) != ISS=false",
                    obs.wb.addr,
                    hex(obs.wb.data)
                ));
            }
            if obs.pred_wb.valid {
                return Err(format!(
                    "{prefix}: predWbValid mismatch: RTL=true (p{} = {}) != ISS=false",
                    obs.pred_wb.addr, obs.pred_wb.data
                ));
            }
        }
    }
    Ok(())
}

fn compare_memory_access(
    prefix: &str,
    obs: RetireObserved,
    exp: &Step,
) -> Result<(), String> {
    match exp.memory {
        Some(m) => {
            if !obs.mem_valid {
                return Err(format!(
                    "{prefix}: memValid mismatch: RTL=false != ISS=true"
                ));
            }
            let exp_is_write = m.op == MemoryOp::Write;
            if obs.mem_is_write != exp_is_write {
                return Err(format!(
                    "{prefix}: memIsWrite mismatch: RTL={} != ISS={exp_is_write}",
                    obs.mem_is_write
                ));
            }
            if obs.mem_space_code != m.space.code() {
                return Err(format!(
                    "{prefix}: memSpace mismatch: RTL={} != ISS={} ({})",
                    obs.mem_space_code,
                    m.space.code(),
                    m.space.name()
                ));
            }
            if obs.mem_addr != m.address {
                return Err(format!(
                    "{prefix}: memAddr mismatch: RTL=0x{} != ISS=0x{}",
                    hex(obs.mem_addr),
                    hex(m.address)
                ));
            }
            if obs.mem_width_code != m.width.code() {
                return Err(format!(
                    "{prefix}: memWidth mismatch: RTL={} != ISS={} ({}B)",
                    obs.mem_width_code,
                    m.width.code(),
                    m.width.bytes()
                ));
            }
            if obs.mem_value != m.value {
                return Err(format!(
                    "{prefix}: memValue mismatch: RTL=0x{} != ISS=0x{}",
                    hex(obs.mem_value),
                    hex(m.value)
                ));
            }
            if obs.mem_cache_code != m.cache.code() {
                return Err(format!(
                    "{prefix}: memCache mismatch: RTL={} != ISS={} ({})",
                    obs.mem_cache_code,
                    m.cache.code(),
                    m.cache.name()
                ));
            }
        }
        None => {
            if obs.mem_valid {
                return Err(format!(
                    "{prefix}: memValid mismatch: RTL=true != ISS=false"
                ));
            }
        }
    }
    Ok(())
}

fn compare_step(
    step_idx: usize,
    cycle: usize,
    obs: RetireObserved,
    exp: &Step,
) -> Result<(), String> {
    let prefix =
        format_mismatch_prefix(step_idx, cycle, exp.pc, &exp.instruction);

    if obs.pc != exp.pc {
        return Err(format!(
            "{prefix}: pc mismatch: RTL=0x{} != ISS=0x{}",
            hex(obs.pc),
            hex(exp.pc)
        ));
    }
    if obs.word != exp.instruction.word() {
        return Err(format!(
            "{prefix}: word mismatch: RTL=0x{} != ISS=0x{}",
            hex(obs.word),
            hex(exp.instruction.word())
        ));
    }
    if obs.halted != exp.halted {
        return Err(format!(
            "{prefix}: halted mismatch: RTL={} != ISS={}",
            obs.halted, exp.halted
        ));
    }

    compare_writeback(&prefix, obs, exp)?;
    compare_memory_access(&prefix, obs, exp)?;
    Ok(())
}

/// Runs `instructions` on the Verilated `Core` in lockstep against `iss::run::Runner`.
///
/// # Errors
///
/// Returns an error immediately on any architectural or memory mismatch,
/// simulation failure, or cycle timeout.
pub fn diff_program(
    instructions: &[Instruction],
    memory: Memory,
    config: &SimConfig,
) -> Result<DiffResult, String> {
    let mut runner = Runner::with_memory(memory.clone());
    let mut steps = 0_usize;

    let final_state = simulate_core(
        instructions,
        memory,
        config,
        |step_idx, cycle, obs| {
            let pc = runner.regs().read_pc();
            let instr_bytes = INSTR_BYTES as u64;
            if !pc.is_multiple_of(instr_bytes) {
                return Err(format!(
                    "cycle {cycle}: unaligned ISS pc 0x{}",
                    hex(pc)
                ));
            }
            let word_idx = usize::try_from(pc / instr_bytes).map_err(|_| {
                format!("cycle {cycle}: ISS pc 0x{} overflows usize", hex(pc))
            })?;
            let inst = instructions.get(word_idx).ok_or_else(|| {
                format!(
                    "cycle {cycle}: ISS pc 0x{} out of range (program has {} instructions)",
                    hex(pc),
                    instructions.len()
                )
            })?;
            let exp = runner.step(inst).map_err(|error| {
                format!("ISS execution failed at step {step_idx}: {error}")
            })?;
            compare_step(step_idx, cycle, obs, &exp)?;
            steps += 1;
            Ok(())
        },
    )?;

    if !runner.is_halted() {
        return Err("RTL halted before ISS executed exit".to_owned());
    }

    let iss_pc = runner.regs().read_pc();
    if final_state.pc != iss_pc {
        return Err(format!(
            "final pc mismatch: RTL=0x{} != ISS=0x{}",
            hex(final_state.pc),
            hex(iss_pc)
        ));
    }

    let mut reg_mismatches = String::new();
    for index in 0..GPR_COUNT {
        let rtl_val = final_state.regs[index];
        let iss_val = runner.regs().read_gpr(index);
        if rtl_val != iss_val {
            let _ = writeln!(
                reg_mismatches,
                "final r{index} mismatch: RTL=0x{} != ISS=0x{}",
                hex(rtl_val),
                hex(iss_val)
            );
        }
    }
    if !reg_mismatches.is_empty() {
        return Err(reg_mismatches.trim_end().to_owned());
    }

    for index in 0..PREDICATE_COUNT {
        let rtl_val = final_state.preds[index];
        let iss_val = runner.regs().read_predicate(index);
        if rtl_val != iss_val {
            return Err(format!(
                "final p{index} mismatch: RTL={rtl_val} != ISS={iss_val}"
            ));
        }
    }

    if final_state.memory != *runner.memory() {
        return Err("final memory state mismatch: RTL != ISS".to_owned());
    }

    Ok(DiffResult {
        steps,
        cycles: final_state.cycles,
        memory: final_state.memory,
        regs: final_state.regs,
        preds: final_state.preds,
        pc: final_state.pc,
    })
}
