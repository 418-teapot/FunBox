//! Loading the ISA table into the runtime model.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use iss_schema::{Entry, Format, Label, Slot, Table};

use super::spec::{Field, FieldKind, InstructionSpec, Isa, fits, width_mask};
use super::word::InstructionWord;

const TABLE: &str = "isa/base.toml";

/// Returns the field `name` carries once `opcode` is bound to `slot`.
fn field(name: &str, slot: &Slot, opcode: u64) -> Result<Field, IsaError> {
    let [msb, lsb] = slot.bits;

    // The bounds keep the width and the shifts below inside a word.
    if msb < lsb || msb >= InstructionWord::BITS {
        return invalid(format!(
            "field {name:?} has invalid bits {lsb}..={msb}"
        ));
    }

    let width = msb - lsb + 1;
    let kind = match slot.kind {
        Label::Opcode if fits(opcode, width) => FieldKind::Fixed(opcode),
        Label::Opcode => {
            return invalid(format!(
                "opcode {opcode:#x} of field {name:?} needs more than \
                 {width} bits"
            ));
        }
        Label::Type => FieldKind::Type,
        Label::Rounding => FieldKind::Rounding,
        Label::Bool => FieldKind::Bool,
        Label::Reserved => FieldKind::Reserved,
        Label::Register => FieldKind::Register,
        Label::Immediate => FieldKind::Immediate,
    };

    Ok(Field {
        name: name.to_owned(),
        lsb,
        width,
        kind,
        role: slot.role,
    })
}

/// Expands `entry` into a spec by binding its opcode to its format.
fn expand(
    entry: Entry,
    formats: &BTreeMap<String, Format>,
) -> Result<InstructionSpec, IsaError> {
    let Some(format) = formats.get(&entry.format) else {
        return invalid(format!(
            "instruction {:?} names the unknown format {:?}",
            entry.name, entry.format
        ));
    };
    let mut fields = Vec::with_capacity(format.fields.len());

    for (name, slot) in &format.fields {
        fields.push(field(name, slot, entry.opcode)?);
    }

    // The codec walks the fields in bit order.
    fields.sort_by_key(|field| std::cmp::Reverse(field.lsb));

    let (mask, pattern) = fixed_pattern(&fields);

    Ok(InstructionSpec {
        name: entry.name,
        operation: entry.operation,
        behavior: entry.behavior,
        fields,
        mask,
        pattern,
    })
}

fn fixed_pattern(fields: &[Field]) -> (u64, u64) {
    let mut mask = 0;
    let mut pattern = 0;

    // Reserved bits are left out of the mask, so the decoder accepts any value
    // there while the encoder (which starts from the pattern) writes zero.
    for field in fields {
        if let FieldKind::Fixed(value) = field.kind {
            mask |= width_mask(field.width) << field.lsb;
            pattern |= value << field.lsb;
        }
    }

    (mask, pattern)
}

fn invalid<T>(message: impl Into<String>) -> Result<T, IsaError> {
    Err(IsaError::Invalid(message.into()))
}

/// Error returned when the ISA table cannot be loaded.
#[derive(Debug)]
pub enum IsaError {
    /// The table cannot be read.
    Io(std::io::Error),
    /// The table does not match the schema of the loader.
    Parse(toml::de::Error),
    /// The table matches the schema but cannot be expanded into words.
    Invalid(String),
}

impl fmt::Display for IsaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => {
                write!(formatter, "cannot read the ISA table: {error}")
            }
            Self::Parse(error) => {
                write!(formatter, "cannot parse the ISA table: {error}")
            }
            Self::Invalid(message) => {
                write!(formatter, "invalid ISA table: {message}")
            }
        }
    }
}

impl std::error::Error for IsaError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Parse(error) => Some(error),
            Self::Invalid(_) => None,
        }
    }
}

impl From<std::io::Error> for IsaError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<toml::de::Error> for IsaError {
    fn from(error: toml::de::Error) -> Self {
        Self::Parse(error)
    }
}

impl Isa {
    /// Returns the path of the ISA table next to this crate.
    #[must_use]
    pub fn path() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(TABLE)
    }

    /// Loads the ISA table next to this crate.
    ///
    /// # Errors
    ///
    /// Returns [`IsaError`] if the table cannot be read, does not match the
    /// schema, or cannot be expanded into instruction words.
    pub fn load() -> Result<Self, IsaError> {
        let source = fs::read_to_string(Self::path())?;

        Self::parse(&source)
    }

    /// Parses the ISA table in `source`.
    pub(super) fn parse(source: &str) -> Result<Self, IsaError> {
        let Table {
            types,
            rounding,
            format,
            instruction,
        } = toml::from_str::<Table>(source)?;
        let mut isa = Self {
            types,
            roundings: rounding,
            instructions: Vec::with_capacity(instruction.len()),
        };

        for entry in instruction {
            isa.instructions.push(expand(entry, &format)?);
        }

        Ok(isa)
    }
}
