use std::collections::VecDeque;

use super::{
    CMD_DMEM_RESP, CMD_IMEM_RESP, CMD_PING, CMD_POLL, CMD_RESET, Client,
    DmemReqEvent, GprWriteback, PollEvent, PredicateWriteback, RetireEvent,
    encode_request,
};
use crate::transport::Transport;

struct MockTransport {
    tx: Vec<u8>,
    rx: VecDeque<u8>,
}

impl MockTransport {
    fn with_rx(bytes: &[u8]) -> Self {
        Self {
            tx: Vec::new(),
            rx: bytes.iter().copied().collect(),
        }
    }
}

impl Transport for MockTransport {
    fn write_all(&mut self, buf: &[u8]) -> Result<(), String> {
        self.tx.extend_from_slice(buf);
        Ok(())
    }

    fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), String> {
        for slot in buf {
            let Some(byte) = self.rx.pop_front() else {
                return Err("unexpected EOF".to_owned());
            };
            *slot = byte;
        }
        Ok(())
    }
}

fn frame_with_xor(body: &[u8]) -> Vec<u8> {
    let mut out = body.to_vec();
    let csum = body.iter().fold(0_u8, |acc, &b| acc ^ b);
    out.push(csum);
    out
}

#[test]
fn encodes_all_request_frames_with_xor_checksum() {
    assert_eq!(encode_request(CMD_PING, &[]), vec![0xA5, 0x01, 0xA4]);
    assert_eq!(encode_request(CMD_RESET, &[]), vec![0xA5, 0x02, 0xA7]);
    assert_eq!(encode_request(CMD_POLL, &[]), vec![0xA5, 0x03, 0xA6]);
    assert_eq!(
        encode_request(CMD_IMEM_RESP, &0x0102_0304_0506_0708_u64.to_le_bytes()),
        vec![
            0xA5, 0x04, 0x08, 0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x01, 0xA9
        ]
    );
    assert_eq!(
        encode_request(CMD_DMEM_RESP, &0x1122_3344_5566_7788_u64.to_le_bytes()),
        vec![
            0xA5, 0x05, 0x88, 0x77, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11, 0x28
        ]
    );
}

#[test]
fn ping_reset_and_resp_commands_roundtrip() {
    let mut rx = Vec::new();
    rx.extend_from_slice(&[0x5A, 0x81, 0x01, 0xDA]);
    rx.extend_from_slice(&[0x5A, 0x80, 0xDA]);
    rx.extend_from_slice(&[0x5A, 0x80, 0xDA]);
    rx.extend_from_slice(&[0x5A, 0x80, 0xDA]);

    let mut client = Client::new(MockTransport::with_rx(&rx));
    assert_eq!(client.ping(), Ok(1));
    assert_eq!(client.reset(), Ok(()));
    assert_eq!(client.imem_resp(0xDEAD_BEEF_CAFE_BABE), Ok(()));
    assert_eq!(client.dmem_resp(0x1234_5678_9ABC_DEF0), Ok(()));

    let tx = client.into_inner().tx;
    assert!(tx.starts_with(&[0xA5, 0x01, 0xA4, 0xA5, 0x02, 0xA7]));
}

#[test]
fn poll_decodes_all_four_event_types_and_bitfields() {
    let mut retire_body = vec![0x5A, 0x90];
    retire_body.extend_from_slice(&0x10_u64.to_le_bytes());
    retire_body.extend_from_slice(&0xAAAA_BBBB_CCCC_DDDD_u64.to_le_bytes());
    retire_body.push(0x80 | 0x2A);
    retire_body.extend_from_slice(&0x0102_0304_0506_0708_u64.to_le_bytes());
    retire_body.push(0xD3);
    retire_body.push(0x05);
    retire_body.extend_from_slice(&0x2000_u64.to_le_bytes());
    retire_body.extend_from_slice(&0xFEED_FACE_CAFE_BEEF_u64.to_le_bytes());

    let mut dmem_body = vec![0x5A, 0x92];
    dmem_body.push(0x22);
    dmem_body.push(0x03);
    dmem_body.extend_from_slice(&0x4004_u64.to_le_bytes());
    dmem_body.extend_from_slice(&0x0_u64.to_le_bytes());

    let mut rx = Vec::new();
    rx.extend_from_slice(&frame_with_xor(&retire_body));
    rx.extend_from_slice(&[
        0x5A, 0x91, 0x18, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xD3,
    ]);
    rx.extend_from_slice(&frame_with_xor(&dmem_body));
    rx.extend_from_slice(&[0x5A, 0x93, 0xC9]);

    let mut client = Client::new(MockTransport::with_rx(&rx));

    assert_eq!(
        client.poll(),
        Ok(PollEvent::Retire(RetireEvent {
            pc: 0x10,
            word: 0xAAAA_BBBB_CCCC_DDDD,
            wb: GprWriteback {
                valid: true,
                addr: 42,
                data: 0x0102_0304_0506_0708,
            },
            halted: false,
            pred_wb: PredicateWriteback {
                valid: false,
                addr: 0,
                data: false,
            },
            mem_valid: true,
            mem_is_write: true,
            mem_space_code: 2,
            mem_addr: 0x2000,
            mem_width_code: 3,
            mem_value: 0xFEED_FACE_CAFE_BEEF,
            mem_cache_code: 5,
        }))
    );
    assert_eq!(client.poll(), Ok(PollEvent::ImemReq { addr: 0x18 }));
    assert_eq!(
        client.poll(),
        Ok(PollEvent::DmemReq(DmemReqEvent {
            is_write: false,
            space_code: 4,
            width_code: 2,
            cache_code: 3,
            addr: 0x4004,
            wdata: 0,
        }))
    );
    assert_eq!(client.poll(), Ok(PollEvent::Busy));
}

#[test]
fn poll_decodes_predicate_writeback_fields_in_mem_flags1() {
    let mut retire_true = vec![0x5A, 0x90];
    retire_true.extend_from_slice(&0x20_u64.to_le_bytes());
    retire_true.extend_from_slice(&0x1111_2222_3333_4444_u64.to_le_bytes());
    retire_true.push(0x00);
    retire_true.extend_from_slice(&0_u64.to_le_bytes());
    retire_true.push(0x00);
    retire_true.push(0xD8); // pred_wb_valid=1, pred_wb_addr=5, pred_wb_data=1, mem_cache=0
    retire_true.extend_from_slice(&0_u64.to_le_bytes());
    retire_true.extend_from_slice(&0_u64.to_le_bytes());

    let mut retire_false = vec![0x5A, 0x90];
    retire_false.extend_from_slice(&0x28_u64.to_le_bytes());
    retire_false.extend_from_slice(&0x5555_6666_7777_8888_u64.to_le_bytes());
    retire_false.push(0x00);
    retire_false.extend_from_slice(&0_u64.to_le_bytes());
    retire_false.push(0x00);
    retire_false.push(0xB2); // pred_wb_valid=1, pred_wb_addr=3, pred_wb_data=0, mem_cache=2
    retire_false.extend_from_slice(&0_u64.to_le_bytes());
    retire_false.extend_from_slice(&0_u64.to_le_bytes());

    let mut rx = Vec::new();
    rx.extend_from_slice(&frame_with_xor(&retire_true));
    rx.extend_from_slice(&frame_with_xor(&retire_false));

    let mut client = Client::new(MockTransport::with_rx(&rx));
    assert_eq!(
        client.poll(),
        Ok(PollEvent::Retire(RetireEvent {
            pc: 0x20,
            word: 0x1111_2222_3333_4444,
            wb: GprWriteback {
                valid: false,
                addr: 0,
                data: 0,
            },
            halted: false,
            pred_wb: PredicateWriteback {
                valid: true,
                addr: 5,
                data: true,
            },
            mem_valid: false,
            mem_is_write: false,
            mem_space_code: 0,
            mem_addr: 0,
            mem_width_code: 0,
            mem_value: 0,
            mem_cache_code: 0,
        }))
    );
    assert_eq!(
        client.poll(),
        Ok(PollEvent::Retire(RetireEvent {
            pc: 0x28,
            word: 0x5555_6666_7777_8888,
            wb: GprWriteback {
                valid: false,
                addr: 0,
                data: 0,
            },
            halted: false,
            pred_wb: PredicateWriteback {
                valid: true,
                addr: 3,
                data: false,
            },
            mem_valid: false,
            mem_is_write: false,
            mem_space_code: 0,
            mem_addr: 0,
            mem_width_code: 0,
            mem_value: 0,
            mem_cache_code: 2,
        }))
    );
}

#[test]
fn poll_decodes_halted_bit_6_in_wb_flags() {
    let mut retire_halt = vec![0x5A, 0x90];
    retire_halt.extend_from_slice(&0x30_u64.to_le_bytes());
    retire_halt.extend_from_slice(&0x0400_0000_0000_0000_u64.to_le_bytes());
    retire_halt.push(0x40); // wb_valid=0, halted=1, wb_addr=0
    retire_halt.extend_from_slice(&0_u64.to_le_bytes());
    retire_halt.push(0x00);
    retire_halt.push(0x00);
    retire_halt.extend_from_slice(&0_u64.to_le_bytes());
    retire_halt.extend_from_slice(&0_u64.to_le_bytes());

    let rx = frame_with_xor(&retire_halt);
    let mut client = Client::new(MockTransport::with_rx(&rx));
    assert_eq!(
        client.poll(),
        Ok(PollEvent::Retire(RetireEvent {
            pc: 0x30,
            word: 0x0400_0000_0000_0000,
            wb: GprWriteback {
                valid: false,
                addr: 0,
                data: 0,
            },
            halted: true,
            pred_wb: PredicateWriteback {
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
        }))
    );
}

#[test]
fn checksum_mismatch_and_rsp_err_and_bad_magic_are_rejected() {
    let mut client =
        Client::new(MockTransport::with_rx(&[0x5A, 0x81, 0x01, 0x00]));
    let err = client.ping().err().unwrap_or_default();
    assert!(err.contains("checksum"));

    for (code, keyword) in [
        (0x01_u8, "checksum"),
        (0x02_u8, "unknown command"),
        (0x03_u8, "invalid state"),
    ] {
        let mut client =
            Client::new(MockTransport::with_rx(&frame_with_xor(&[
                0x5A, 0xFF, code,
            ])));
        let err = client.poll().err().unwrap_or_default();
        assert!(
            err.contains(keyword),
            "expected {keyword:?} in error {err:?}"
        );
    }

    let mut client = Client::new(MockTransport::with_rx(&[0x5B, 0x80, 0xDB]));
    let err = client.reset().err().unwrap_or_default();
    assert!(err.contains("magic"));
}
