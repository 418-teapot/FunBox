//! UART binary protocol v1 frame codec and client.

use crate::transport::Transport;

#[cfg(test)]
mod test;

/// Protocol version supported by this loader (`0x01`).
pub const PROTOCOL_VERSION: u8 = 0x01;

/// Request frame magic byte (Host -> FPGA).
pub const REQ_MAGIC: u8 = 0xA5;

/// Response frame magic byte (FPGA -> Host).
pub const RSP_MAGIC: u8 = 0x5A;

/// Ping command (`0` payload bytes -> `RSP_PONG`).
pub const CMD_PING: u8 = 0x01;
/// Reset core command (`0` payload bytes -> `RSP_ACK`).
pub const CMD_RESET: u8 = 0x02;
/// Poll next core event command (`0` payload bytes -> `RSP_EV_*`).
pub const CMD_POLL: u8 = 0x03;
/// Instruction memory read response (`8` payload bytes: `word` LE -> `RSP_ACK`).
pub const CMD_IMEM_RESP: u8 = 0x04;
/// Data memory response (`8` payload bytes: `rdata` LE -> `RSP_ACK`).
pub const CMD_DMEM_RESP: u8 = 0x05;

/// Acknowledge response (`0` payload bytes).
pub const RSP_ACK: u8 = 0x80;
/// Ping response (`1` payload byte: `version`).
pub const RSP_PONG: u8 = 0x81;
/// Retired instruction event (`43` payload bytes).
pub const RSP_EV_RETIRE: u8 = 0x90;
/// Instruction fetch request event (`8` payload bytes).
pub const RSP_EV_IMEM_REQ: u8 = 0x91;
/// Data memory request event (`18` payload bytes).
pub const RSP_EV_DMEM_REQ: u8 = 0x92;
/// Core busy / no pending event (`0` payload bytes).
pub const RSP_EV_BUSY: u8 = 0x93;
/// Protocol error response (`1` payload byte: error code).
pub const RSP_ERR: u8 = 0xFF;

/// Error code: request checksum mismatch.
pub const ERR_CHECKSUM: u8 = 0x01;
/// Error code: unknown command byte.
pub const ERR_UNKNOWN_CMD: u8 = 0x02;
/// Error code: command invalid in current bridge state.
pub const ERR_INVALID_STATE: u8 = 0x03;

const RETIRE_PAYLOAD_LEN: usize = 43;
const IMEM_REQ_PAYLOAD_LEN: usize = 8;
const DMEM_REQ_PAYLOAD_LEN: usize = 18;

/// Decoded GPR writeback fields from `RSP_EV_RETIRE`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GprWriteback {
    /// Whether the instruction wrote back to a GPR.
    pub valid: bool,
    /// Target GPR index (`0..64`).
    pub addr: usize,
    /// Value written back to the GPR.
    pub data: u64,
}

/// Decoded predicate writeback fields from `RSP_EV_RETIRE` `mem_flags1`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PredicateWriteback {
    /// Whether the instruction wrote back to a predicate register.
    pub valid: bool,
    /// Target predicate register index (`0..8`).
    pub addr: usize,
    /// Boolean value written back to the predicate register.
    pub data: bool,
}

/// Decoded `RSP_EV_RETIRE` payload.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RetireEvent {
    /// Retired instruction PC.
    pub pc: u64,
    /// Retired 64-bit instruction word.
    pub word: u64,
    /// GPR writeback fields packed in `wb_flags` and `wb_data`.
    pub wb: GprWriteback,
    /// Whether this instruction halted execution (`exit`).
    pub halted: bool,
    /// Predicate writeback fields packed in `mem_flags1`.
    pub pred_wb: PredicateWriteback,
    /// Whether the instruction performed a data memory access.
    pub mem_valid: bool,
    /// `true` for store, `false` for load.
    pub mem_is_write: bool,
    /// Encoded address space code (`0..=5`).
    pub mem_space_code: u64,
    /// Effective byte address accessed.
    pub mem_addr: u64,
    /// Encoded access width code (`0..=3`).
    pub mem_width_code: u64,
    /// Read or written value (zero-extended to 64 bits).
    pub mem_value: u64,
    /// Encoded cache policy code (`0..=6`).
    pub mem_cache_code: u64,
}

/// Decoded `RSP_EV_DMEM_REQ` payload.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DmemReqEvent {
    /// `true` for store, `false` for load.
    pub is_write: bool,
    /// Encoded address space code.
    pub space_code: u64,
    /// Encoded access width code.
    pub width_code: u64,
    /// Encoded cache policy code.
    pub cache_code: u64,
    /// Effective byte address.
    pub addr: u64,
    /// Store data (little-endian 64-bit word).
    pub wdata: u64,
}

/// Event returned by [`Client::poll`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PollEvent {
    /// Core retired an instruction.
    Retire(RetireEvent),
    /// Core is requesting an instruction fetch at `addr`.
    ImemReq {
        /// Fetch byte address.
        addr: u64,
    },
    /// Core is requesting a data memory read or write.
    DmemReq(DmemReqEvent),
    /// Core has no pending I/O or retirement event right now.
    Busy,
}

/// Computes the XOR checksum across `bytes`.
#[must_use]
pub fn xor_checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0_u8, |acc, &byte| acc ^ byte)
}

/// Encodes a host request frame `[0xA5, cmd, payload..., checksum]`.
#[must_use]
pub fn encode_request(cmd: u8, payload: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(payload.len() + 3);
    frame.push(REQ_MAGIC);
    frame.push(cmd);
    frame.extend_from_slice(payload);
    frame.push(xor_checksum(&frame));
    frame
}

fn read_u64_le(bytes: &[u8], offset: usize) -> Result<u64, String> {
    let slice = bytes
        .get(offset..offset + 8)
        .ok_or_else(|| format!("truncated u64 field at offset {offset}"))?;
    let buf: [u8; 8] = slice
        .try_into()
        .map_err(|_| format!("invalid u64 slice length at offset {offset}"))?;
    Ok(u64::from_le_bytes(buf))
}

const fn response_payload_len(status: u8) -> Option<usize> {
    match status {
        RSP_ACK | RSP_EV_BUSY => Some(0),
        RSP_PONG | RSP_ERR => Some(1),
        RSP_EV_RETIRE => Some(RETIRE_PAYLOAD_LEN),
        RSP_EV_IMEM_REQ => Some(IMEM_REQ_PAYLOAD_LEN),
        RSP_EV_DMEM_REQ => Some(DMEM_REQ_PAYLOAD_LEN),
        _ => None,
    }
}

fn format_bridge_error(code: u8) -> String {
    let meaning = match code {
        ERR_CHECKSUM => "checksum error",
        ERR_UNKNOWN_CMD => "unknown command",
        ERR_INVALID_STATE => "invalid state",
        _ => "unrecognized error code",
    };
    format!("FPGA bridge returned RSP_ERR (0x{code:02x}: {meaning})")
}

fn decode_retire(payload: &[u8]) -> Result<RetireEvent, String> {
    if payload.len() != RETIRE_PAYLOAD_LEN {
        return Err(format!(
            "invalid RSP_EV_RETIRE payload length {} (expected {RETIRE_PAYLOAD_LEN})",
            payload.len()
        ));
    }
    let wb_flags = payload[16];
    let mem_flags0 = payload[25];
    let mem_flags1 = payload[26];

    Ok(RetireEvent {
        pc: read_u64_le(payload, 0)?,
        word: read_u64_le(payload, 8)?,
        wb: GprWriteback {
            valid: (wb_flags & 0x80) != 0,
            addr: usize::from(wb_flags & 0x3F),
            data: read_u64_le(payload, 17)?,
        },
        halted: (wb_flags & 0x40) != 0,
        pred_wb: PredicateWriteback {
            valid: (mem_flags1 & 0x80) != 0,
            addr: usize::from((mem_flags1 >> 4) & 0x07),
            data: (mem_flags1 & 0x08) != 0,
        },
        mem_valid: (mem_flags0 & 0x80) != 0,
        mem_is_write: (mem_flags0 & 0x40) != 0,
        mem_space_code: u64::from((mem_flags0 >> 3) & 0x07),
        mem_addr: read_u64_le(payload, 27)?,
        mem_width_code: u64::from(mem_flags0 & 0x03),
        mem_value: read_u64_le(payload, 35)?,
        mem_cache_code: u64::from(mem_flags1 & 0x07),
    })
}

fn decode_dmem_req(payload: &[u8]) -> Result<DmemReqEvent, String> {
    if payload.len() != DMEM_REQ_PAYLOAD_LEN {
        return Err(format!(
            "invalid RSP_EV_DMEM_REQ payload length {} (expected {DMEM_REQ_PAYLOAD_LEN})",
            payload.len()
        ));
    }
    let flags0 = payload[0];
    let flags1 = payload[1];

    Ok(DmemReqEvent {
        is_write: (flags0 & 0x80) != 0,
        space_code: u64::from((flags0 >> 3) & 0x07),
        width_code: u64::from(flags0 & 0x03),
        cache_code: u64::from(flags1 & 0x07),
        addr: read_u64_le(payload, 2)?,
        wdata: read_u64_le(payload, 10)?,
    })
}

/// UART protocol v1 client wrapping any [`Transport`].
pub struct Client<T> {
    transport: T,
}

impl<T: Transport> Client<T> {
    /// Creates a new protocol client over `transport`.
    #[must_use]
    pub const fn new(transport: T) -> Self {
        Self { transport }
    }

    /// Consumes the client and returns the underlying transport.
    #[must_use]
    pub fn into_inner(self) -> T {
        self.transport
    }

    fn send_and_recv(
        &mut self,
        cmd: u8,
        payload: &[u8],
    ) -> Result<(u8, Vec<u8>), String> {
        let req = encode_request(cmd, payload);
        self.transport.write_all(&req)?;

        let mut header = [0_u8; 2];
        self.transport.read_exact(&mut header)?;
        let magic = header[0];
        let status = header[1];

        if magic != RSP_MAGIC {
            return Err(format!(
                "invalid response magic 0x{magic:02x} (expected 0x{RSP_MAGIC:02x})"
            ));
        }

        let payload_len = response_payload_len(status)
            .ok_or_else(|| format!("unknown response status 0x{status:02x}"))?;

        let mut rest = vec![0_u8; payload_len + 1];
        self.transport.read_exact(&mut rest)?;
        let (rsp_payload, checksum_slice) = rest.split_at(payload_len);
        let received_checksum = checksum_slice[0];

        let expected_checksum = magic ^ status ^ xor_checksum(rsp_payload);
        if received_checksum != expected_checksum {
            return Err(format!(
                "response checksum mismatch for status 0x{status:02x}: got 0x{received_checksum:02x}, expected 0x{expected_checksum:02x}"
            ));
        }

        if status == RSP_ERR {
            return Err(format_bridge_error(rsp_payload[0]));
        }

        Ok((status, rsp_payload.to_vec()))
    }

    /// Sends `CMD_PING` and returns the protocol version byte from `RSP_PONG`.
    ///
    /// # Errors
    ///
    /// Returns an error on transport failure, malformed response, `RSP_ERR`,
    /// unexpected status, or unsupported protocol version.
    pub fn ping(&mut self) -> Result<u8, String> {
        let (status, payload) = self.send_and_recv(CMD_PING, &[])?;
        if status != RSP_PONG {
            return Err(format!(
                "unexpected response status 0x{status:02x} for CMD_PING (expected 0x{RSP_PONG:02x})"
            ));
        }
        let version = payload[0];
        if version != PROTOCOL_VERSION {
            return Err(format!(
                "unsupported FPGA protocol version 0x{version:02x} (expected 0x{PROTOCOL_VERSION:02x})"
            ));
        }
        Ok(version)
    }

    /// Sends `CMD_RESET` and waits for `RSP_ACK`.
    ///
    /// # Errors
    ///
    /// Returns an error on transport failure, malformed response, `RSP_ERR`, or
    /// unexpected status.
    pub fn reset(&mut self) -> Result<(), String> {
        self.expect_ack(CMD_RESET, &[], "CMD_RESET")
    }

    /// Sends `CMD_POLL` and decodes the returned [`PollEvent`].
    ///
    /// # Errors
    ///
    /// Returns an error on transport failure, malformed response, `RSP_ERR`, or
    /// unexpected status.
    pub fn poll(&mut self) -> Result<PollEvent, String> {
        let (status, payload) = self.send_and_recv(CMD_POLL, &[])?;
        match status {
            RSP_EV_RETIRE => Ok(PollEvent::Retire(decode_retire(&payload)?)),
            RSP_EV_IMEM_REQ => Ok(PollEvent::ImemReq {
                addr: read_u64_le(&payload, 0)?,
            }),
            RSP_EV_DMEM_REQ => {
                Ok(PollEvent::DmemReq(decode_dmem_req(&payload)?))
            }
            RSP_EV_BUSY => Ok(PollEvent::Busy),
            _ => Err(format!(
                "unexpected response status 0x{status:02x} for CMD_POLL"
            )),
        }
    }

    /// Sends `CMD_IMEM_RESP` with fetched instruction `word` and waits for `RSP_ACK`.
    ///
    /// # Errors
    ///
    /// Returns an error on transport failure, malformed response, `RSP_ERR`, or
    /// unexpected status.
    pub fn imem_resp(&mut self, word: u64) -> Result<(), String> {
        self.expect_ack(CMD_IMEM_RESP, &word.to_le_bytes(), "CMD_IMEM_RESP")
    }

    /// Sends `CMD_DMEM_RESP` with read data `rdata` (or `0` for writes) and waits for `RSP_ACK`.
    ///
    /// # Errors
    ///
    /// Returns an error on transport failure, malformed response, `RSP_ERR`, or
    /// unexpected status.
    pub fn dmem_resp(&mut self, rdata: u64) -> Result<(), String> {
        self.expect_ack(CMD_DMEM_RESP, &rdata.to_le_bytes(), "CMD_DMEM_RESP")
    }

    fn expect_ack(
        &mut self,
        cmd: u8,
        payload: &[u8],
        cmd_name: &str,
    ) -> Result<(), String> {
        let (status, _) = self.send_and_recv(cmd, payload)?;
        if status != RSP_ACK {
            return Err(format!(
                "unexpected response status 0x{status:02x} for {cmd_name} (expected 0x{RSP_ACK:02x})"
            ));
        }
        Ok(())
    }
}
