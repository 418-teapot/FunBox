//! Errors of the assembly text tools.

use std::fmt;

/// What is wrong with one line of assembly source.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SourceErrorKind {
    /// The ISA has no instruction of this name.
    UnknownInstruction(String),
    /// The ISA has no type of this name.
    UnknownType(String),
    /// The mnemonic carries a modifier the template of the format does not
    /// place here, such as `.none` or `.false`.
    UnknownModifier(String),
    /// The text does not continue with what the template states here.
    Expected(String),
    /// The line ends before the template reaches its last operand.
    MissingOperand,
    /// The operands are not separated by commas.
    MissingComma,
    /// The line continues past the last operand of the template.
    TrailingText(String),
    /// The operand is not a general-purpose register or a predicate.
    InvalidRegister(String),
    /// The index is outside the registers or the predicates of the ISA.
    RegisterOutOfRange(String),
    /// The operand is not an immediate value.
    InvalidImmediate(String),
    /// The immediate is outside the range the ISA accepts.
    ImmediateOutOfRange(String),
    /// The format cannot hold the value the text states for a field.
    Encoding(crate::Error),
}

impl fmt::Display for SourceErrorKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownInstruction(name) => {
                write!(formatter, "the ISA has no instruction {name:?}")
            }
            Self::UnknownType(name) => {
                write!(formatter, "the ISA has no type {name:?}")
            }
            Self::UnknownModifier(text) => {
                write!(formatter, "{text:?} is not a modifier here")
            }
            Self::Expected(text) => write!(formatter, "expected {text}"),
            Self::MissingOperand => {
                write!(formatter, "another operand is missing")
            }
            Self::MissingComma => {
                write!(formatter, "the operands are not separated by commas")
            }
            Self::TrailingText(text) => {
                write!(formatter, "unexpected text {text:?}")
            }
            Self::InvalidRegister(text) => {
                write!(formatter, "{text:?} is not a register or a predicate")
            }
            Self::RegisterOutOfRange(text) => {
                write!(
                    formatter,
                    "the index {text:?} is outside the registers or predicates \
                     of the ISA"
                )
            }
            Self::InvalidImmediate(text) => {
                write!(formatter, "{text:?} is not an immediate")
            }
            Self::ImmediateOutOfRange(text) => {
                write!(
                    formatter,
                    "the immediate {text:?} is outside -2147483648..=4294967295"
                )
            }
            Self::Encoding(error) => {
                write!(formatter, "the format cannot hold the text: {error}")
            }
        }
    }
}

/// An error in one line of assembly source.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceError {
    line: usize,
    column: usize,
    kind: SourceErrorKind,
}

impl SourceError {
    /// The error `kind` at the character boundary `position` of `text`, line
    /// `line` of the source.
    pub(super) fn new(
        line: usize,
        text: &str,
        position: usize,
        kind: SourceErrorKind,
    ) -> Self {
        Self {
            line,
            column: text[..position].chars().count() + 1,
            kind,
        }
    }

    /// The 1-based number of the line the error stands in.
    #[must_use]
    pub const fn line(&self) -> usize {
        self.line
    }

    /// The 1-based column of the character the error stands at.
    #[must_use]
    pub const fn column(&self) -> usize {
        self.column
    }

    /// What is wrong with the line.
    #[must_use]
    pub const fn kind(&self) -> &SourceErrorKind {
        &self.kind
    }
}

impl fmt::Display for SourceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}:{}: {}", self.line, self.column, self.kind)
    }
}

impl std::error::Error for SourceError {}
