//! Instructions, the words that encode them, and their construction.

pub mod error;
pub mod format;
mod semantic;
pub mod spec;

#[cfg(test)]
mod test;

use std::fmt;

pub use self::semantic::{Guard, MemoryAddr, RegOrImm, SemanticInst};

use self::error::Error;
use self::format::{FieldKind, FieldSpec, fits};
use self::spec::{InstructionSpec, Operation};
use crate::value::{
    AccessWidth, AddressSpace, CachePolicy, Condition, Extension, RoundingMode,
    Type, Value, offset_code, offset_from_code,
};
use crate::{GPR_COUNT, INSTRUCTIONS, PREDICATE_COUNT};

/// One instruction: the static definition of it and the word that encodes it.
///
/// Both fields are private, so every instruction comes from
/// [`Instruction::new`] or [`decode`], which check the encoding.
#[derive(Clone, Copy)]
pub struct Instruction {
    spec: &'static InstructionSpec,
    word: u64,
}

impl Instruction {
    /// Pairs `spec` with `word`, if `word` encodes it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidEncoding`] when `word` does not carry the fixed
    /// bits of `spec`, or when any field holds a code the ISA does not define.
    pub fn new(
        spec: &'static InstructionSpec,
        word: u64,
    ) -> Result<Self, Error> {
        if word & spec.mask() != spec.pattern() {
            return Err(Error::InvalidEncoding);
        }

        let instruction = Self { spec, word };
        instruction.check_fields()?;

        Ok(instruction)
    }

    /// The static definition of the instruction.
    #[must_use]
    pub const fn spec(&self) -> &'static InstructionSpec {
        self.spec
    }

    /// The 64-bit word that encodes the instruction, its reserved bits as they
    /// stand.
    #[must_use]
    pub const fn word(&self) -> u64 {
        self.word
    }

    /// The value of the field called `name`, decoded as the kind of the field
    /// states it.
    #[must_use]
    pub fn value(&self, name: &str) -> Option<Value> {
        let field = self.spec.field(name)?;
        let code = field.read(self.word);

        Some(match field.kind {
            FieldKind::Type => Value::Type(Type::from_code(code)?),
            FieldKind::Rounding => {
                Value::Rounding(RoundingMode::from_code(code)?)
            }
            FieldKind::Condition => {
                Value::Condition(Condition::from_code(code)?)
            }
            FieldKind::Bool => Value::Flag(code != 0),
            FieldKind::Gpr => Value::Gpr(usize::try_from(code).ok()?),
            FieldKind::Predicate => {
                Value::Predicate(usize::try_from(code).ok()?)
            }
            FieldKind::Immediate => Value::Immediate(u32::try_from(code).ok()?),
            FieldKind::Space => Value::Space(AddressSpace::from_code(code)?),
            FieldKind::Width => Value::Width(AccessWidth::from_code(code)?),
            FieldKind::Cache => Value::Cache(CachePolicy::from_code(code)?),
            FieldKind::Extension => {
                Value::Extension(Extension::from_code(code)?)
            }
            FieldKind::Offset => {
                Value::Offset(offset_from_code(code, field.width())?)
            }
            FieldKind::Opcode | FieldKind::Reserved => return None,
        })
    }

    /// The type the field called `name` stores.
    #[must_use]
    pub fn type_of(&self, name: &str) -> Option<Type> {
        match self.value(name)? {
            Value::Type(kind) => Some(kind),
            _ => None,
        }
    }

    /// The rounding mode the field called `name` stores.
    #[must_use]
    pub fn rounding_of(&self, name: &str) -> Option<RoundingMode> {
        match self.value(name)? {
            Value::Rounding(mode) => Some(mode),
            _ => None,
        }
    }

    /// The comparison condition the field called `name` stores.
    #[must_use]
    pub fn condition_of(&self, name: &str) -> Option<Condition> {
        match self.value(name)? {
            Value::Condition(cond) => Some(cond),
            _ => None,
        }
    }

    /// The flag the field called `name` stores.
    #[must_use]
    pub fn flag_of(&self, name: &str) -> Option<bool> {
        match self.value(name)? {
            Value::Flag(flag) => Some(flag),
            _ => None,
        }
    }

    /// The index of the general-purpose register the field called `name`
    /// stores.
    #[must_use]
    pub fn gpr_of(&self, name: &str) -> Option<usize> {
        match self.value(name)? {
            Value::Gpr(index) => Some(index),
            _ => None,
        }
    }

    /// The index of the predicate the field called `name` stores.
    #[must_use]
    pub fn predicate_of(&self, name: &str) -> Option<usize> {
        match self.value(name)? {
            Value::Predicate(index) => Some(index),
            _ => None,
        }
    }

    /// The immediate the field called `name` stores.
    #[must_use]
    pub fn immediate_of(&self, name: &str) -> Option<u32> {
        match self.value(name)? {
            Value::Immediate(imm) => Some(imm),
            _ => None,
        }
    }

    /// The address space the field called `name` stores.
    #[must_use]
    pub fn space_of(&self, name: &str) -> Option<AddressSpace> {
        match self.value(name)? {
            Value::Space(space) => Some(space),
            _ => None,
        }
    }

    /// The access width the field called `name` stores.
    #[must_use]
    pub fn width_of(&self, name: &str) -> Option<AccessWidth> {
        match self.value(name)? {
            Value::Width(width) => Some(width),
            _ => None,
        }
    }

    /// The cache policy the field called `name` stores.
    #[must_use]
    pub fn cache_of(&self, name: &str) -> Option<CachePolicy> {
        match self.value(name)? {
            Value::Cache(policy) => Some(policy),
            _ => None,
        }
    }

    /// The extension the field called `name` stores.
    #[must_use]
    pub fn extension_of(&self, name: &str) -> Option<Extension> {
        match self.value(name)? {
            Value::Extension(extension) => Some(extension),
            _ => None,
        }
    }

    /// The signed byte offset the field called `name` stores.
    #[must_use]
    pub fn offset_of(&self, name: &str) -> Option<i32> {
        match self.value(name)? {
            Value::Offset(offset) => Some(offset),
            _ => None,
        }
    }

    fn check_fields(&self) -> Result<(), Error> {
        for field in self.spec.format.fields {
            match field.kind {
                FieldKind::Type => {
                    Type::from_code(field.read(self.word))
                        .ok_or(Error::InvalidEncoding)?;
                }
                FieldKind::Rounding => {
                    RoundingMode::from_code(field.read(self.word))
                        .ok_or(Error::InvalidEncoding)?;
                }
                FieldKind::Condition => {
                    Condition::from_code(field.read(self.word))
                        .ok_or(Error::InvalidEncoding)?;
                }
                FieldKind::Gpr => {
                    check_index(field.read(self.word), GPR_COUNT)?;
                }
                FieldKind::Predicate => {
                    check_index(field.read(self.word), PREDICATE_COUNT)?;
                }
                FieldKind::Space => {
                    let space = AddressSpace::from_code(field.read(self.word))
                        .ok_or(Error::InvalidEncoding)?;
                    if !space.supports(self.spec.operation) {
                        return Err(Error::InvalidEncoding);
                    }
                }
                FieldKind::Width => {
                    AccessWidth::from_code(field.read(self.word))
                        .ok_or(Error::InvalidEncoding)?;
                }
                FieldKind::Cache => {
                    let policy = CachePolicy::from_code(field.read(self.word))
                        .ok_or(Error::InvalidEncoding)?;
                    if !policy.supports(self.spec.operation) {
                        return Err(Error::InvalidEncoding);
                    }
                }
                FieldKind::Extension => {
                    Extension::from_code(field.read(self.word))
                        .ok_or(Error::InvalidEncoding)?;
                }
                FieldKind::Offset => {
                    offset_from_code(field.read(self.word), field.width())
                        .ok_or(Error::InvalidEncoding)?;
                }
                FieldKind::Opcode
                | FieldKind::Bool
                | FieldKind::Reserved
                | FieldKind::Immediate => {}
            }
        }

        Ok(())
    }
}

impl PartialEq for Instruction {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.spec, other.spec) && self.word == other.word
    }
}

impl Eq for Instruction {}

impl fmt::Debug for Instruction {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "Instruction {{ name: {:?}, word: {:#018x} }}",
            self.spec.name, self.word
        )
    }
}

/// Builds the word of one instruction, field by field.
///
/// The word starts at the fixed bits of the instruction, with its reserved bits
/// zero, and a field that carries an operand is set exactly once.
#[derive(Clone, Copy, Debug)]
pub struct WordBuilder {
    spec: &'static InstructionSpec,
    word: u64,
    filled: u64,
}

impl WordBuilder {
    pub(crate) const fn new(spec: &'static InstructionSpec) -> Self {
        Self {
            spec,
            word: spec.pattern(),
            filled: 0,
        }
    }

    /// Stores `value` in the field called `name`.
    ///
    /// # Errors
    ///
    /// Returns an error when the format has no such field
    /// ([`Error::UnknownField`]), when the field already holds a value
    /// ([`Error::DuplicateField`]), when `value` has another kind than the
    /// field ([`Error::WrongKind`]), when it is too wide for the bits of the
    /// field ([`Error::TooWide`]), when it is the index of a register or a
    /// predicate and that index is at or past [`GPR_COUNT`] or
    /// [`PREDICATE_COUNT`] respectively ([`Error::RegisterOutOfRange`]), or
    /// when the instruction does not support that value for the field
    /// ([`Error::UnsupportedValue`]).
    pub fn set(mut self, name: &str, value: Value) -> Result<Self, Error> {
        let Some(index) = self
            .spec
            .format
            .fields
            .iter()
            .position(|field| field.name == name)
        else {
            return Err(Error::UnknownField(name.to_owned()));
        };

        if self.filled & (1 << index) != 0 {
            return Err(Error::DuplicateField(name.to_owned()));
        }

        let field = &self.spec.format.fields[index];
        let code = code_of(self.spec.operation, field, name, value)?;

        if !fits(code, field.width()) {
            return Err(Error::TooWide(name.to_owned()));
        }

        self.word |= code << field.lsb;
        self.filled |= 1 << index;

        Ok(self)
    }

    /// Builds the instruction, once every field that carries an operand is
    /// set.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnsetField`] for a field that carries an operand and
    /// stays unset, and the errors of [`Instruction::new`] for a word that
    /// does not encode the instruction.
    pub fn build(self) -> Result<Instruction, Error> {
        for (index, field) in self.spec.format.fields.iter().enumerate() {
            if field.needs_value() && self.filled & (1 << index) == 0 {
                return Err(Error::UnsetField(field.name.to_owned()));
            }
        }

        Instruction::new(self.spec, self.word)
    }
}

fn code_of(
    operation: Operation,
    field: &FieldSpec,
    name: &str,
    value: Value,
) -> Result<u64, Error> {
    let code = match (field.kind, value) {
        (FieldKind::Type, Value::Type(kind)) => kind.code(),
        (FieldKind::Rounding, Value::Rounding(mode)) => mode.code(),
        (FieldKind::Condition, Value::Condition(cond)) => cond.code(),
        (FieldKind::Bool, Value::Flag(flag)) => u64::from(flag),
        (FieldKind::Immediate, Value::Immediate(imm)) => u64::from(imm),
        (FieldKind::Gpr, Value::Gpr(index)) => {
            checked_code(name, index, GPR_COUNT)?
        }
        (FieldKind::Predicate, Value::Predicate(index)) => {
            checked_code(name, index, PREDICATE_COUNT)?
        }
        (FieldKind::Space, Value::Space(space)) => {
            if !space.supports(operation) {
                return Err(Error::UnsupportedValue(name.to_owned()));
            }
            space.code()
        }
        (FieldKind::Width, Value::Width(width)) => width.code(),
        (FieldKind::Cache, Value::Cache(policy)) => {
            if !policy.supports(operation) {
                return Err(Error::UnsupportedValue(name.to_owned()));
            }
            policy.code()
        }
        (FieldKind::Extension, Value::Extension(extension)) => extension.code(),
        (FieldKind::Offset, Value::Offset(offset)) => {
            offset_code(offset, field.width())
                .ok_or_else(|| Error::TooWide(name.to_owned()))?
        }
        _ => return Err(Error::WrongKind(name.to_owned())),
    };

    Ok(code)
}

fn checked_code(name: &str, index: usize, count: usize) -> Result<u64, Error> {
    if index >= count {
        return Err(Error::RegisterOutOfRange(name.to_owned()));
    }

    Ok(index as u64)
}

fn check_index(code: u64, count: usize) -> Result<(), Error> {
    match usize::try_from(code) {
        Ok(index) if index < count => Ok(()),
        _ => Err(Error::InvalidEncoding),
    }
}

/// Decodes `word` into the instruction of the ISA that it encodes.
///
/// # Errors
///
/// Returns [`Error::InvalidEncoding`] when no instruction of the ISA carries
/// the fixed bits of `word`, or when a field of it holds a code that the ISA
/// does not define.
pub fn decode(word: u64) -> Result<Instruction, Error> {
    let spec = INSTRUCTIONS
        .iter()
        .copied()
        .find(|spec| word & spec.mask() == spec.pattern())
        .ok_or(Error::InvalidEncoding)?;

    Instruction::new(spec, word)
}
