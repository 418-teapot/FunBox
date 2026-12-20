use std::collections::VecDeque;

use isa::{AddressSpace, asm};
use iss::memory::{Memory, MemoryOp};
use iss::run::{Runner, Writeback};

use super::{diff_program, run_program};
use crate::protocol::{
    CMD_DMEM_RESP, CMD_IMEM_RESP, CMD_PING, CMD_POLL, CMD_RESET, Client,
    PROTOCOL_VERSION, REQ_MAGIC, RSP_ACK, RSP_EV_BUSY, RSP_EV_DMEM_REQ,
    RSP_EV_IMEM_REQ, RSP_EV_RETIRE, RSP_MAGIC, RSP_PONG, xor_checksum,
};
use crate::transport::Transport;
use iss::trace::serialize_jsonl;

#[derive(Clone, Copy)]
enum ScriptedPoll {
    Busy,
    ImemReq(u64),
    DmemReq {
        is_write: bool,
        space_code: u8,
        width_code: u8,
        cache_code: u8,
        addr: u64,
        wdata: u64,
    },
    Retire {
        pc: u64,
        word: u64,
        wb_valid: bool,
        wb_addr: u8,
        wb_data: u64,
        halted: bool,
        pred_wb_valid: bool,
        pred_wb_addr: u8,
        pred_wb_data: bool,
        mem_valid: bool,
        mem_is_write: bool,
        mem_space_code: u8,
        mem_width_code: u8,
        mem_cache_code: u8,
        mem_addr: u64,
        mem_value: u64,
    },
}

struct ScriptedTransport {
    polls: VecDeque<ScriptedPoll>,
    rx: VecDeque<u8>,
    cmd_buf: Vec<u8>,
}

impl ScriptedTransport {
    fn new(polls: Vec<ScriptedPoll>) -> Self {
        Self {
            polls: polls.into(),
            rx: VecDeque::new(),
            cmd_buf: Vec::new(),
        }
    }

    fn push_rsp(&mut self, status: u8, payload: &[u8]) {
        self.rx.push_back(RSP_MAGIC);
        self.rx.push_back(status);
        self.rx.extend(payload);
        let csum = RSP_MAGIC ^ status ^ xor_checksum(payload);
        self.rx.push_back(csum);
    }

    fn process_frames(&mut self) -> Result<(), String> {
        while self.cmd_buf.len() >= 3 {
            if self.cmd_buf[0] != REQ_MAGIC {
                return Err("bad magic from host".to_owned());
            }
            let cmd = self.cmd_buf[1];
            let payload_len = match cmd {
                CMD_PING | CMD_RESET | CMD_POLL => 0,
                CMD_IMEM_RESP | CMD_DMEM_RESP => 8,
                _ => return Err(format!("unknown cmd 0x{cmd:02x}")),
            };
            if self.cmd_buf.len() < payload_len + 3 {
                return Ok(());
            }
            let frame: Vec<u8> =
                self.cmd_buf.drain(..payload_len + 3).collect();
            let body = &frame[..payload_len + 2];
            let csum = frame[payload_len + 2];
            assert_eq!(xor_checksum(body), csum);

            match cmd {
                CMD_PING => self.push_rsp(RSP_PONG, &[PROTOCOL_VERSION]),
                CMD_RESET | CMD_IMEM_RESP | CMD_DMEM_RESP => {
                    self.push_rsp(RSP_ACK, &[]);
                }
                CMD_POLL => {
                    let Some(ev) = self.polls.pop_front() else {
                        return Err("scripted polls exhausted".to_owned());
                    };
                    self.push_poll_event(ev);
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn push_poll_event(&mut self, ev: ScriptedPoll) {
        match ev {
            ScriptedPoll::Busy => {
                self.push_rsp(RSP_EV_BUSY, &[]);
            }
            ScriptedPoll::ImemReq(addr) => {
                self.push_rsp(RSP_EV_IMEM_REQ, &addr.to_le_bytes());
            }
            ScriptedPoll::DmemReq {
                is_write,
                space_code,
                width_code,
                cache_code,
                addr,
                wdata,
            } => {
                let mut p = Vec::with_capacity(18);
                let f0 = (u8::from(is_write) << 7)
                    | ((space_code & 0x07) << 3)
                    | (width_code & 0x03);
                let f1 = cache_code & 0x07;
                p.push(f0);
                p.push(f1);
                p.extend_from_slice(&addr.to_le_bytes());
                p.extend_from_slice(&wdata.to_le_bytes());
                self.push_rsp(RSP_EV_DMEM_REQ, &p);
            }
            ScriptedPoll::Retire {
                pc,
                word,
                wb_valid,
                wb_addr,
                wb_data,
                halted,
                pred_wb_valid,
                pred_wb_addr,
                pred_wb_data,
                mem_valid,
                mem_is_write,
                mem_space_code,
                mem_width_code,
                mem_cache_code,
                mem_addr,
                mem_value,
            } => {
                let mut p = Vec::with_capacity(43);
                p.extend_from_slice(&pc.to_le_bytes());
                p.extend_from_slice(&word.to_le_bytes());
                p.push(
                    (u8::from(wb_valid) << 7)
                        | (u8::from(halted) << 6)
                        | (wb_addr & 0x3F),
                );
                p.extend_from_slice(&wb_data.to_le_bytes());
                p.push(
                    (u8::from(mem_valid) << 7)
                        | (u8::from(mem_is_write) << 6)
                        | ((mem_space_code & 0x07) << 3)
                        | (mem_width_code & 0x03),
                );
                p.push(
                    (u8::from(pred_wb_valid) << 7)
                        | ((pred_wb_addr & 0x07) << 4)
                        | (u8::from(pred_wb_data) << 3)
                        | (mem_cache_code & 0x07),
                );
                p.extend_from_slice(&mem_addr.to_le_bytes());
                p.extend_from_slice(&mem_value.to_le_bytes());
                self.push_rsp(RSP_EV_RETIRE, &p);
            }
        }
    }
}

impl Transport for ScriptedTransport {
    fn write_all(&mut self, buf: &[u8]) -> Result<(), String> {
        self.cmd_buf.extend_from_slice(buf);
        self.process_frames()
    }

    fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), String> {
        for slot in buf {
            let Some(byte) = self.rx.pop_front() else {
                return Err("unexpected EOF from mock FPGA".to_owned());
            };
            *slot = byte;
        }
        Ok(())
    }
}

fn code_u8(code: u64) -> u8 {
    u8::try_from(code).unwrap_or(0)
}

fn build_iss_script(
    program: &str,
    init_mem: &Memory,
) -> (Vec<isa::Instruction>, Vec<ScriptedPoll>) {
    let insts = asm::assemble(program)
        .unwrap_or_else(|e| unreachable!("valid asm: {e}"));
    let mut runner = Runner::with_memory(init_mem.clone());
    let steps = runner
        .run(&insts)
        .unwrap_or_else(|e| unreachable!("valid iss run: {e}"));
    let mut polls = Vec::new();
    for (idx, step) in steps.iter().enumerate() {
        polls.push(ScriptedPoll::ImemReq(step.pc));
        if idx == 0 {
            polls.push(ScriptedPoll::Busy);
        }
        if let Some(mem) = step.memory {
            polls.push(ScriptedPoll::DmemReq {
                is_write: mem.op == MemoryOp::Write,
                space_code: code_u8(mem.space.code()),
                width_code: code_u8(mem.width.code()),
                cache_code: code_u8(mem.cache.code()),
                addr: mem.address,
                wdata: if mem.op == MemoryOp::Write {
                    mem.value
                } else {
                    0
                },
            });
        }
        let (
            wb_valid,
            wb_addr,
            wb_data,
            pred_wb_valid,
            pred_wb_addr,
            pred_wb_data,
        ) = match step.writeback {
            Some(Writeback::Gpr { register, value }) => {
                (true, code_u8(register as u64), value, false, 0, false)
            }
            Some(Writeback::Predicate { register, value }) => {
                (false, 0, 0, true, code_u8(register as u64), value)
            }
            None => (false, 0, 0, false, 0, false),
        };
        let (
            mem_valid,
            mem_is_write,
            mem_space_code,
            mem_width_code,
            mem_cache_code,
            mem_addr,
            mem_value,
        ) = step.memory.map_or((false, false, 0, 0, 0, 0, 0), |m| {
            (
                true,
                m.op == MemoryOp::Write,
                code_u8(m.space.code()),
                code_u8(m.width.code()),
                code_u8(m.cache.code()),
                m.address,
                m.value,
            )
        });
        polls.push(ScriptedPoll::Retire {
            pc: step.pc,
            word: step.instruction.word(),
            wb_valid,
            wb_addr,
            wb_data,
            halted: step.halted,
            pred_wb_valid,
            pred_wb_addr,
            pred_wb_data,
            mem_valid,
            mem_is_write,
            mem_space_code,
            mem_width_code,
            mem_cache_code,
            mem_addr,
            mem_value,
        });
    }
    (insts, polls)
}

#[test]
fn run_program_handles_empty_program_and_multi_space_program() {
    let mut client =
        Client::new(ScriptedTransport::new(vec![ScriptedPoll::ImemReq(0)]));
    let empty_err = run_program(&mut client, &[], Memory::new())
        .err()
        .unwrap_or_default();
    assert!(
        empty_err.contains("out of range"),
        "unexpected err: {empty_err}"
    );

    let mut mem = Memory::new();
    assert!(
        mem.load(AddressSpace::Global, 0x100, &[0x34, 0x12, 0, 0])
            .is_ok()
    );
    assert!(mem.load(AddressSpace::Shared, 0x200, &[0; 8]).is_ok());
    let src = "\
        @pt r1 = load.ca global[r0+0x100] : u32\n\
        r2 = add r1, 0x10 : u64\n\
        @pt shared[r0+0x200] = store.wb r2 : u32\n\
        exit\n";
    let (insts, polls) = build_iss_script(src, &mem);
    let mut client = Client::new(ScriptedTransport::new(polls));
    let res = run_program(&mut client, &insts, mem)
        .unwrap_or_else(|e| unreachable!("run failed: {e}"));
    let jsonl = serialize_jsonl(&res.trace)
        .unwrap_or_else(|e| unreachable!("serialize failed: {e}"));
    let lines: Vec<&str> = jsonl.lines().collect();
    assert_eq!(lines.len(), 5);
    assert!(lines[0].contains(r#""writes":{"r1":"0000000000001234"}"#));
    assert!(lines[1].contains(r#""writes":{"r2":"0000000000001244"}"#));
    assert!(lines[2].contains(
        r#""memory":[{"op":"write","space":"shared","address":"0000000000000200","width":4,"value":"00001244","cache":"wb"}]"#
    ));
    assert!(lines[4].contains(r#""pc":"0000000000000018""#));
    assert_eq!(
        res.memory.read_bytes(AddressSpace::Shared, 0x200, 4),
        Ok(vec![0x44, 0x12, 0x00, 0x00])
    );
}

#[test]
fn diff_program_passes_and_reports_register_and_memory_mismatches() {
    let mut mem = Memory::new();
    assert!(
        mem.load(AddressSpace::Global, 0x0, &[0x78, 0x56, 0, 0])
            .is_ok()
    );
    assert!(mem.load(AddressSpace::Local, 0x40, &[0; 4]).is_ok());
    assert!(
        mem.load(AddressSpace::Param, 0x80, &[0x21, 0x43, 0, 0])
            .is_ok()
    );
    let src = "\
        @pt r3 = load.ca global[r0+0x0] : u16\n\
        @pt r4 = load.ca param[r0+0x80] : u16\n\
        r5 = add r3, r4 : u64\n\
        @pt local[r0+0x40] = store.wb r5 : u16\n\
        exit\n";
    let (insts, polls) = build_iss_script(src, &mem);

    let mut client = Client::new(ScriptedTransport::new(polls.clone()));
    let res = diff_program(&mut client, &insts, mem.clone())
        .unwrap_or_else(|e| unreachable!("diff should pass: {e}"));
    assert_eq!(res.steps, 5);
    assert_eq!(res.pc, 32);
    assert_eq!(res.regs[5], 0x9999);

    let mut reg_bad = polls.clone();
    if let Some(ScriptedPoll::Retire { wb_data, .. }) = reg_bad.get_mut(3) {
        *wb_data = 0xDEAD;
    }
    let mut client = Client::new(ScriptedTransport::new(reg_bad));
    let err = diff_program(&mut client, &insts, mem.clone())
        .err()
        .unwrap_or_default();
    assert!(err.contains("wbData mismatch"));

    let mut mem_bad = polls.clone();
    for ev in &mut mem_bad {
        if let ScriptedPoll::Retire {
            mem_is_write: true,
            mem_addr,
            ..
        } = ev
        {
            *mem_addr = 0x44;
        }
    }
    let mut client = Client::new(ScriptedTransport::new(mem_bad));
    let err = diff_program(&mut client, &insts, mem.clone())
        .err()
        .unwrap_or_default();
    assert!(err.contains("memAddr mismatch"));

    let mut dmem_bad = polls;
    for ev in &mut dmem_bad {
        if let ScriptedPoll::DmemReq {
            is_write: true,
            wdata,
            ..
        } = ev
        {
            *wdata = 0xBEEF;
        }
    }
    let mut client = Client::new(ScriptedTransport::new(dmem_bad));
    let err = diff_program(&mut client, &insts, mem)
        .err()
        .unwrap_or_default();
    assert!(err.contains("final memory state mismatch"));

    let mut busy_client =
        Client::new(ScriptedTransport::new(vec![ScriptedPoll::Busy; 64]));
    let err = run_program(&mut busy_client, &insts, Memory::new())
        .err()
        .unwrap_or_default();
    assert!(err.contains("timed out at step 0"));
}

#[test]
fn diff_and_run_program_support_predicate_writebacks_and_diagnostics() {
    let mut mem = Memory::new();
    assert!(mem.load(AddressSpace::Global, 0x100, &[0; 8]).is_ok());
    let src = "\
        r1 = add r0, 0x10 : s64\n\
        p0 = cmp.gt r1, 0x0 : s64\n\
        p1 = cmp.lt r1, 0x0 : s64\n\
        pt = cmp.eq r1, 0x0 : s64\n\
        @p0 global[r0+0x100] = store.wb r1 : u64\n\
        @p1 r2 = load.ca global[r0+0x100] : u64\n\
        exit\n";
    let (insts, polls) = build_iss_script(src, &mem);

    let mut client = Client::new(ScriptedTransport::new(polls.clone()));
    let run_res = run_program(&mut client, &insts, mem.clone())
        .unwrap_or_else(|e| unreachable!("run should pass: {e}"));
    let jsonl = serialize_jsonl(&run_res.trace)
        .unwrap_or_else(|e| unreachable!("serialize failed: {e}"));
    let lines: Vec<&str> = jsonl.lines().collect();
    assert_eq!(lines.len(), 8);
    assert!(lines[1].contains(r#""writes":{"p0":"true"}"#));
    assert!(lines[2].contains(r#""writes":{"p1":"false"}"#));
    assert!(lines[7].contains(
        r#""preds":[true,false,false,false,false,false,false,true]"#
    ));

    let mut client = Client::new(ScriptedTransport::new(polls.clone()));
    let diff_res = diff_program(&mut client, &insts, mem.clone())
        .unwrap_or_else(|e| unreachable!("diff should pass: {e}"));
    assert!(diff_res.preds[0]);
    assert!(!diff_res.preds[1]);
    assert!(diff_res.preds[7]);

    for (expected_err, bad_data, bad_addr, bad_valid) in [
        ("predWbData mismatch", false, 0, true),
        ("predWbAddr mismatch", true, 3, true),
        ("predWbValid mismatch", true, 0, false),
    ] {
        let mut bad_polls = polls.clone();
        for ev in &mut bad_polls {
            if let ScriptedPoll::Retire {
                pc: 8,
                pred_wb_data,
                pred_wb_addr,
                pred_wb_valid,
                ..
            } = ev
            {
                *pred_wb_data = bad_data;
                *pred_wb_addr = bad_addr;
                *pred_wb_valid = bad_valid;
            }
        }
        let mut client = Client::new(ScriptedTransport::new(bad_polls));
        let err = diff_program(&mut client, &insts, mem.clone())
            .err()
            .unwrap_or_default();
        assert!(err.contains(expected_err), "unexpected err: {err}");
    }
}

#[test]
fn run_and_diff_execute_branch_loop_and_halt_at_exit() {
    let src = "\
        r1 = add r0, 0x1 : u64\n\
        r2 = add r0, 0x0 : u64\n\
    ^loop:\n\
        r2 = add r2, r1 : u64\n\
        r1 = add r1, 0x1 : u64\n\
        p0 = cmp.le r1, 0x3 : u64\n\
        @p0 br ^loop\n\
        @!p0 br ^done\n\
        r2 = add r0, 0xdead : u64\n\
    ^done:\n\
        exit\n";
    let (insts, polls) = build_iss_script(src, &Memory::new());

    let mut client = Client::new(ScriptedTransport::new(polls.clone()));
    let run_res = run_program(&mut client, &insts, Memory::new())
        .unwrap_or_else(|e| unreachable!("run failed: {e}"));
    let jsonl = serialize_jsonl(&run_res.trace)
        .unwrap_or_else(|e| unreachable!("serialize failed: {e}"));
    let lines: Vec<&str> = jsonl.lines().collect();
    assert_eq!(lines.len(), 17);
    assert!(
        lines[15].contains(r#""step":15,"offset":64,"pc":"0000000000000040""#)
    );
    assert!(lines[16].contains(r#""kind":"final","pc":"0000000000000040""#));

    let mut client = Client::new(ScriptedTransport::new(polls.clone()));
    let diff_res = diff_program(&mut client, &insts, Memory::new())
        .unwrap_or_else(|e| unreachable!("diff failed: {e}"));
    assert_eq!(diff_res.steps, 16);
    assert_eq!(diff_res.pc, 64);
    assert_eq!(diff_res.regs[2], 6);

    let mut bad_halt = polls;
    for ev in &mut bad_halt {
        if let ScriptedPoll::Retire { pc: 0, halted, .. } = ev {
            *halted = true;
        }
    }
    let mut client = Client::new(ScriptedTransport::new(bad_halt));
    let err = diff_program(&mut client, &insts, Memory::new())
        .err()
        .unwrap_or_default();
    assert!(err.contains("halted mismatch"), "unexpected err: {err}");
}
