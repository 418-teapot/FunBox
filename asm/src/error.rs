//! Diagnostics emitted by the assembler frontend.

use std::fmt;

use crate::span::Span;

/// What is wrong with a line of assembly source.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SourceErrorKind {
    /// The ISA has no instruction of this name.
    UnknownInstruction(String),
    /// The instruction does not accept a predicate.
    UnexpectedPredicate(String),
    /// The ISA has no type of this name.
    UnknownType(String),
    /// The type is not supported by this instruction.
    UnsupportedType(String),
    /// The rounding mode is not supported for the operand type.
    UnsupportedRounding(String),
    /// The ISA has no comparison condition of this name.
    UnknownCondition(String),
    /// The comparison condition is not supported for the operand type.
    UnsupportedCondition(String),
    /// The ISA has no address space of this name.
    UnknownSpace(String),
    /// The address space is not supported by this instruction.
    UnsupportedSpace(String),
    /// The cache policy is not supported by this instruction.
    UnsupportedCache(String),
    /// The mnemonic carries a modifier that is not accepted here, such as
    /// `.none` or `.false`.
    UnknownModifier(String),
    /// The mnemonic carries a duplicate or conflicting modifier.
    DuplicateModifier(String),
    /// The text does not continue with what the syntax states here.
    Expected(String),
    /// The line ends before the instruction reaches its last operand.
    MissingOperand,
    /// The operands are not separated by commas.
    MissingComma,
    /// The line continues past the last expected token.
    TrailingText(String),
    /// The operand is not a general-purpose register or a predicate.
    InvalidRegister(String),
    /// The index is outside the registers or the predicates of the ISA.
    RegisterOutOfRange(String),
    /// The operand is not an immediate value.
    InvalidImmediate(String),
    /// The immediate is outside the range the ISA accepts.
    ImmediateOutOfRange(String),
    /// The operand is not a byte offset of an address.
    InvalidOffset(String),
    /// The byte offset is outside the range the offset field accepts.
    OffsetOutOfRange {
        /// The offset text as written.
        text: String,
        /// The smallest offset the field accepts.
        min: i32,
        /// The largest offset the field accepts.
        max: i32,
    },
    /// A shared element across left-hand side and operands does not match.
    MismatchedOperand(String),
    /// The format cannot hold the value the text states for a field.
    Encoding(isa::Error),
    /// The label name or branch target syntax is invalid.
    InvalidLabel(String),
    /// A label was defined more than once.
    DuplicateLabel(String),
    /// A branch references a label that was never defined.
    UndefinedLabel(String),
    /// A label at the end of the source has no following instruction.
    DanglingLabel(String),
    /// A label definition has non-comment text on the same line.
    LabelNotStandalone(String),
}

impl fmt::Display for SourceErrorKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownInstruction(name) => {
                write!(formatter, "the ISA has no instruction {name:?}")
            }
            Self::UnexpectedPredicate(name) => {
                write!(
                    formatter,
                    "the instruction {name:?} does not accept a predicate"
                )
            }
            Self::UnknownType(name) => {
                write!(formatter, "the ISA has no type {name:?}")
            }
            Self::UnsupportedType(name) => {
                write!(formatter, "the type {name:?} is not supported here")
            }
            Self::UnsupportedRounding(name) => {
                write!(
                    formatter,
                    "the rounding mode {name:?} is not supported here"
                )
            }
            Self::UnknownCondition(name) => {
                write!(formatter, "the ISA has no condition {name:?}")
            }
            Self::UnsupportedCondition(name) => {
                write!(
                    formatter,
                    "the condition {name:?} is not supported here"
                )
            }
            Self::UnknownSpace(name) => {
                write!(formatter, "the ISA has no address space {name:?}")
            }
            Self::UnsupportedSpace(name) => {
                write!(
                    formatter,
                    "the address space {name:?} is not supported here"
                )
            }
            Self::UnsupportedCache(name) => {
                write!(
                    formatter,
                    "the cache policy {name:?} is not supported here"
                )
            }
            Self::UnknownModifier(text) => {
                write!(formatter, "{text:?} is not a modifier here")
            }
            Self::DuplicateModifier(text) => {
                write!(formatter, "duplicate modifier {text:?}")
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
            Self::InvalidRegister(_)
            | Self::RegisterOutOfRange(_)
            | Self::InvalidImmediate(_)
            | Self::ImmediateOutOfRange(_)
            | Self::InvalidOffset(_)
            | Self::OffsetOutOfRange { .. }
            | Self::MismatchedOperand(_)
            | Self::Encoding(_) => self.fmt_operand_error(formatter),
            Self::InvalidLabel(_)
            | Self::DuplicateLabel(_)
            | Self::UndefinedLabel(_)
            | Self::DanglingLabel(_)
            | Self::LabelNotStandalone(_) => self.fmt_label_error(formatter),
        }
    }
}

impl SourceErrorKind {
    fn fmt_operand_error(
        &self,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        match self {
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
            Self::InvalidOffset(text) => {
                write!(formatter, "{text:?} is not an offset")
            }
            Self::OffsetOutOfRange { text, min, max } => {
                write!(
                    formatter,
                    "the offset {text:?} is outside {min}..={max}"
                )
            }
            Self::MismatchedOperand(label) => {
                write!(
                    formatter,
                    "operand for {label:?} does not match left-hand side"
                )
            }
            Self::Encoding(error) => {
                write!(formatter, "the format cannot hold the text: {error}")
            }
            _ => Ok(()),
        }
    }

    fn fmt_label_error(
        &self,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        match self {
            Self::InvalidLabel(text) => {
                write!(formatter, "{text:?} is not a valid label")
            }
            Self::DuplicateLabel(name) => {
                write!(formatter, "label {name:?} is already defined")
            }
            Self::UndefinedLabel(name) => {
                write!(formatter, "label {name:?} is not defined")
            }
            Self::DanglingLabel(name) => {
                write!(formatter, "label {name:?} has no following instruction")
            }
            Self::LabelNotStandalone(text) => {
                write!(
                    formatter,
                    "label definition must stand on its own line; unexpected \
                     {text:?}"
                )
            }
            _ => Ok(()),
        }
    }
}

/// An error in one line of assembly source, anchored by a [`Span`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceError {
    span: Span,
    column: usize,
    source_line: String,
    kind: SourceErrorKind,
}

impl SourceError {
    /// Constructs a [`SourceError`] at `span` within `line_text`.
    #[must_use]
    pub fn new(span: Span, line_text: &str, kind: SourceErrorKind) -> Self {
        let prefix_end = span.start.min(line_text.len());
        let column = line_text
            .get(..prefix_end)
            .map_or(prefix_end, |prefix| prefix.chars().count())
            + 1;

        Self {
            span,
            column,
            source_line: line_text.to_owned(),
            kind,
        }
    }

    /// Source span where the diagnostic applies.
    #[must_use]
    pub const fn span(&self) -> Span {
        self.span
    }

    /// The 1-based number of the line the error stands in.
    #[must_use]
    pub const fn line(&self) -> usize {
        self.span.line
    }

    /// The 1-based column of the character the error stands at.
    #[must_use]
    pub const fn column(&self) -> usize {
        self.column
    }

    /// The raw source line text associated with this diagnostic.
    #[must_use]
    pub fn source_line(&self) -> &str {
        &self.source_line
    }

    /// What is wrong with the line.
    #[must_use]
    pub const fn kind(&self) -> &SourceErrorKind {
        &self.kind
    }
}

impl fmt::Display for SourceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}:{}: {}",
            self.span.line, self.column, self.kind
        )
    }
}

impl std::error::Error for SourceError {}
