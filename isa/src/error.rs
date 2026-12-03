//! Errors of encoding and decoding.

use std::fmt;

/// Error returned when a word does not encode, or does not decode as, an
/// instruction of the ISA.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Error {
    /// The fixed bits of the word, or a code of one of its fields, match no
    /// instruction of the ISA.
    InvalidEncoding,
    /// The format has no field of that name.
    UnknownField(String),
    /// The word leaves a field that carries an operand unset.
    UnsetField(String),
    /// The field already holds a value.
    DuplicateField(String),
    /// The value is too wide for the bits of the field.
    TooWide(String),
    /// The value has a kind other than the one of the field.
    WrongKind(String),
    /// The index is outside the register file.
    RegisterOutOfRange(String),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidEncoding => {
                write!(formatter, "not an instruction of the ISA")
            }
            Self::UnknownField(name) => {
                write!(formatter, "the format has no field {name:?}")
            }
            Self::UnsetField(name) => {
                write!(formatter, "the field {name:?} is unset")
            }
            Self::DuplicateField(name) => {
                write!(formatter, "the field {name:?} is set twice")
            }
            Self::TooWide(name) => {
                write!(
                    formatter,
                    "the value of the field {name:?} is too wide for its bits"
                )
            }
            Self::WrongKind(name) => {
                write!(
                    formatter,
                    "the value does not fit the kind of the field {name:?}"
                )
            }
            Self::RegisterOutOfRange(name) => {
                write!(
                    formatter,
                    "the register of the field {name:?} is not in the file"
                )
            }
        }
    }
}

impl std::error::Error for Error {}
