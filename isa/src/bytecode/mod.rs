//! The binary form of instructions: their words, least significant byte first.
//!
//! A program is a sequence of 64-bit words, one per instruction, each written
//! little-endian, so the file holds no header, address or padding and its
//! length is a multiple of [`WIDTH`].

#[cfg(test)]
mod test;

use std::fmt;

use crate::Instruction;

/// Number of bytes one instruction takes in the binary form.
pub const WIDTH: usize = 8;

/// An error of the binary form.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    /// The input ends with bytes that do not fill a word.
    Truncated {
        /// Offset of the first byte of the partial word.
        offset: usize,
        /// Number of bytes past the last whole word.
        remaining: usize,
    },
    /// The word at `offset` does not encode an instruction of the ISA.
    InvalidWord {
        /// Offset of the first byte of the word.
        offset: usize,
        /// The word itself.
        word: u64,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { offset, remaining } => write!(
                formatter,
                "at byte {offset}: the input ends with {remaining} of the \
                 {WIDTH} bytes of a word"
            ),
            Self::InvalidWord { offset, word } => write!(
                formatter,
                "at byte {offset}: {word:#018x} is not an instruction"
            ),
        }
    }
}

impl std::error::Error for Error {}

/// The binary form of `instructions`.
#[must_use]
pub fn encode(instructions: &[Instruction]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(instructions.len() * WIDTH);

    for instruction in instructions {
        bytes.extend_from_slice(&instruction.word().to_le_bytes());
    }

    bytes
}

/// The instructions the binary form `bytes` holds.
///
/// # Errors
///
/// Returns [`Error::InvalidWord`] for the first word that does not encode an
/// instruction, and [`Error::Truncated`] when the input ends inside a word.
pub fn decode(bytes: &[u8]) -> Result<Vec<Instruction>, Error> {
    let mut instructions = Vec::with_capacity(bytes.len() / WIDTH);

    for (index, chunk) in bytes.chunks_exact(WIDTH).enumerate() {
        let offset = index * WIDTH;
        let mut word = [0_u8; WIDTH];

        for (byte, read) in word.iter_mut().zip(chunk) {
            *byte = *read;
        }

        let word = u64::from_le_bytes(word);
        let instruction = crate::decode(word)
            .map_err(|_| Error::InvalidWord { offset, word })?;

        instructions.push(instruction);
    }

    let remaining = bytes.len() % WIDTH;

    if remaining != 0 {
        return Err(Error::Truncated {
            offset: bytes.len() - remaining,
            remaining,
        });
    }

    Ok(instructions)
}
