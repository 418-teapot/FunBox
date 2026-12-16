//! Byte-oriented transport abstraction and serial port backend.

use std::io::{Read, Write};
use std::time::Duration;

use serialport::{
    ClearBuffer, DataBits, FlowControl, Parity, SerialPort, StopBits,
};

/// Default UART baud rate for `FunBox`.
pub const DEFAULT_BAUD_RATE: u32 = 115_200;

/// Default serial read/write timeout.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(2);

/// Abstract bidirectional byte transport for UART frames.
pub trait Transport {
    /// Writes all bytes in `buf` to the transport.
    ///
    /// # Errors
    ///
    /// Returns a descriptive error string if the write fails.
    fn write_all(&mut self, buf: &[u8]) -> Result<(), String>;

    /// Reads exactly `buf.len()` bytes from the transport.
    ///
    /// # Errors
    ///
    /// Returns a descriptive error string if the read times out or fails.
    fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), String>;
}

/// Serial port [`Transport`] configured for 8N1 framing.
pub struct SerialTransport {
    port_name: String,
    port: Box<dyn SerialPort>,
}

impl SerialTransport {
    /// Opens `port_name` at `baud_rate` (8N1) using [`DEFAULT_TIMEOUT`].
    ///
    /// # Errors
    ///
    /// Returns an error if the serial port cannot be opened or configured.
    pub fn open(port_name: &str, baud_rate: u32) -> Result<Self, String> {
        Self::open_with_timeout(port_name, baud_rate, DEFAULT_TIMEOUT)
    }

    /// Opens `port_name` at `baud_rate` (8N1) with a custom read/write timeout.
    ///
    /// # Errors
    ///
    /// Returns an error if the serial port cannot be opened or configured.
    pub fn open_with_timeout(
        port_name: &str,
        baud_rate: u32,
        timeout: Duration,
    ) -> Result<Self, String> {
        let port = serialport::new(port_name, baud_rate)
            .data_bits(DataBits::Eight)
            .parity(Parity::None)
            .stop_bits(StopBits::One)
            .flow_control(FlowControl::None)
            .timeout(timeout)
            .open()
            .map_err(|error| {
                format!(
                    "cannot open serial port {port_name:?} at {baud_rate} baud: {error}"
                )
            })?;
        port.clear(ClearBuffer::Input).map_err(|error| {
            format!(
                "cannot clear serial input buffer on {port_name:?}: {error}"
            )
        })?;

        Ok(Self {
            port_name: port_name.to_owned(),
            port,
        })
    }
}

impl Transport for SerialTransport {
    fn write_all(&mut self, buf: &[u8]) -> Result<(), String> {
        self.port.write_all(buf).map_err(|error| {
            format!("serial write failed on {:?}: {error}", self.port_name)
        })?;
        self.port.flush().map_err(|error| {
            format!("serial flush failed on {:?}: {error}", self.port_name)
        })
    }

    fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), String> {
        self.port.read_exact(buf).map_err(|error| {
            format!("serial read failed on {:?}: {error}", self.port_name)
        })
    }
}
