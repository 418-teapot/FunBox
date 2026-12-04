//! Splitting, reading and writing the assembly templates of the formats.

use std::fmt::Write as _;

use crate::format::{FieldKind, FieldSpec};
use crate::instruction::{Instruction, Value};
use crate::spec::InstructionSpec;
use crate::{GPR_COUNT, PREDICATE_TRUE, RoundingMode, Type};

use super::cursor::Cursor;
use super::error::SourceErrorKind;

/// The placeholder that stands for the name of the instruction.
const NAME: &str = "name";

/// What a template asks the text for at one position.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Piece {
    Literal(&'static str),
    Blank,
    Name,
    Field(&'static FieldSpec),
}

pub(super) type Mismatch = (usize, SourceErrorKind);

/// The template of one format, split into the parts the tools need.
#[derive(Debug)]
pub(super) struct Template {
    spec: &'static InstructionSpec,
    pieces: Vec<Piece>,
    /// Index of the first [`Piece::Blank`]: the place the operands start at.
    split: usize,
    operands: Vec<&'static FieldSpec>,
}

impl Template {
    /// Splits the assembly template of the format of `spec`.
    ///
    /// # Panics
    ///
    /// Panics if the template of `spec` names a field the format lacks, names
    /// a field twice, or separates its operands with anything but commas. The
    /// tests of the formats hold the templates of the ISA to this shape.
    pub(super) fn new(spec: &'static InstructionSpec) -> Self {
        let pieces = split(spec);
        let split = pieces
            .iter()
            .position(|piece| *piece == Piece::Blank)
            .unwrap_or(pieces.len());
        let mut fields: Vec<&'static FieldSpec> = Vec::new();
        let mut operands: Vec<&'static FieldSpec> = Vec::new();
        let mut commas = 0;

        for (index, piece) in pieces.iter().enumerate() {
            match *piece {
                Piece::Field(field) => {
                    // Each field holds one value and must be set once.
                    assert!(
                        !fields.contains(&field),
                        "the template of {} assembles the field {:?} twice",
                        spec.name,
                        field.name
                    );

                    fields.push(field);

                    if index >= split {
                        operands.push(field);
                    }
                }
                Piece::Literal(literal) if index >= split => {
                    assert!(
                        literal == ",",
                        "the template of {} separates operands with {literal:?}",
                        spec.name
                    );
                    commas += 1;
                }
                Piece::Literal(_) | Piece::Blank | Piece::Name => {}
            }
        }

        assert!(
            commas == operands.len().saturating_sub(1),
            "the template of {} does not separate its operands with commas",
            spec.name
        );

        Self {
            spec,
            pieces,
            split,
            operands,
        }
    }

    /// The instruction this template states the assembly of.
    pub(super) const fn spec(&self) -> &'static InstructionSpec {
        self.spec
    }

    /// Reads one instruction at `cursor`, which stands at its mnemonic.
    pub(super) fn read(
        &self,
        cursor: &mut Cursor<'_>,
    ) -> Result<Instruction, Mismatch> {
        let mut values = Vec::with_capacity(self.pieces.len());

        for piece in &self.pieces[..self.split] {
            match *piece {
                Piece::Literal(literal) => read_literal(cursor, literal)?,
                Piece::Blank => {}
                Piece::Name => read_literal(cursor, self.spec.name)?,
                Piece::Field(field) => {
                    let value = read_modifier(cursor, field)?;
                    values.push((field.name, value));
                }
            }
        }

        self.read_operands(cursor, &mut values)?;

        let mut builder = self.spec.builder();

        for (label, value) in values {
            let encoding = builder.set(label, value);
            builder = encoding
                .map_err(|error| (0, SourceErrorKind::Encoding(error)))?;
        }

        builder
            .build()
            .map_err(|error| (0, SourceErrorKind::Encoding(error)))
    }

    fn read_operands(
        &self,
        cursor: &mut Cursor<'_>,
        values: &mut Vec<(&'static str, Value)>,
    ) -> Result<(), Mismatch> {
        if let Some(character) = cursor.peek()
            && !character.is_whitespace()
        {
            let start = cursor.pos();

            if cursor.eat(".") {
                let name = cursor.take_while(is_name_char);

                return Err((
                    start,
                    SourceErrorKind::UnknownModifier(format!(".{name}")),
                ));
            }

            let rest = trailing_text(cursor);

            return Err((
                start,
                SourceErrorKind::TrailingText(rest.to_owned()),
            ));
        }

        for (index, field) in self.operands.iter().copied().enumerate() {
            cursor.skip_blanks();

            if index > 0 {
                let comma = cursor.eat(",");
                let position = cursor.pos();

                if cursor.at_end() {
                    return Err((position, SourceErrorKind::MissingOperand));
                }

                if !comma {
                    return Err((position, SourceErrorKind::MissingComma));
                }

                cursor.skip_blanks();
            }

            if cursor.at_end() {
                return Err((cursor.pos(), SourceErrorKind::MissingOperand));
            }

            values.push((field.name, read_value(cursor, field)?));
        }

        cursor.skip_blanks();

        if !cursor.at_end() {
            let start = cursor.pos();
            let rest = trailing_text(cursor);

            return Err((
                start,
                SourceErrorKind::TrailingText(rest.to_owned()),
            ));
        }

        Ok(())
    }

    /// Writes the canonical text of `instruction`.
    pub(super) fn write(&self, instruction: &Instruction) -> String {
        let mut text = String::new();

        for (index, piece) in self.pieces.iter().enumerate() {
            match *piece {
                Piece::Literal(literal) => text.push_str(literal),
                Piece::Blank => text.push(' '),
                Piece::Name => text.push_str(self.spec.name),
                Piece::Field(field) => {
                    let Some(value) = instruction.value(field.name) else {
                        continue;
                    };

                    if index < self.split {
                        write_modifier(&mut text, field, value);
                    } else {
                        write_operand(&mut text, value);
                    }
                }
            }
        }

        text
    }
}

fn split(spec: &'static InstructionSpec) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut rest = spec.format.assembly;

    loop {
        let Some(open) = rest.find('{') else {
            push_literal(&mut pieces, rest);

            break;
        };

        push_literal(&mut pieces, &rest[..open]);

        let tail = &rest[open + 1..];
        let close = tail.find('}').unwrap_or(tail.len());
        let label = &tail[..close];

        pieces.push(placeholder(spec, label));

        rest = tail.get(close + 1..).unwrap_or("");
    }

    pieces
}

fn placeholder(spec: &'static InstructionSpec, label: &'static str) -> Piece {
    let Some(field) = spec.field(label) else {
        assert!(
            label == NAME,
            "the template of {} assembles the unknown placeholder {{{label}}}",
            spec.name
        );

        return Piece::Name;
    };

    assert!(
        field.needs_value(),
        "the template of {} assembles the field {:?}, which carries no operand",
        spec.name,
        field.name
    );

    Piece::Field(field)
}

fn push_literal(pieces: &mut Vec<Piece>, literal: &'static str) {
    let mut start = 0;
    let mut blank = None;

    for (index, character) in literal.char_indices() {
        let is_blank = character.is_whitespace();

        if blank.is_some_and(|previous| previous != is_blank) {
            push_run(pieces, &literal[start..index], blank == Some(true));
            start = index;
        }

        blank = Some(is_blank);
    }

    if let Some(is_blank) = blank {
        push_run(pieces, &literal[start..], is_blank);
    }
}

fn push_run(pieces: &mut Vec<Piece>, text: &'static str, is_blank: bool) {
    if is_blank {
        pieces.push(Piece::Blank);
    } else {
        pieces.push(Piece::Literal(text));
    }
}

fn read_literal(
    cursor: &mut Cursor<'_>,
    literal: &str,
) -> Result<(), Mismatch> {
    let start = cursor.pos();
    let mut offset = 0;

    for character in literal.chars() {
        if cursor.peek() == Some(character) {
            cursor.bump();
            offset += character.len_utf8();
        } else {
            return Err((
                start + offset,
                SourceErrorKind::Expected(format!("{:?}", &literal[offset..])),
            ));
        }
    }

    Ok(())
}

fn read_modifier(
    cursor: &mut Cursor<'_>,
    field: &'static FieldSpec,
) -> Result<Value, Mismatch> {
    match field.kind {
        FieldKind::Rounding | FieldKind::Bool => {
            Ok(read_optional(cursor, field))
        }
        FieldKind::Type => read_type(cursor),
        FieldKind::Opcode
        | FieldKind::Reserved
        | FieldKind::Gpr
        | FieldKind::Predicate
        | FieldKind::Immediate => Err((
            cursor.pos(),
            SourceErrorKind::Expected("a modifier".to_owned()),
        )),
    }
}

fn read_type(cursor: &mut Cursor<'_>) -> Result<Value, Mismatch> {
    let start = cursor.pos();
    let name = cursor.take_while(is_name_char);

    if name.is_empty() {
        return Err((
            start,
            SourceErrorKind::Expected("a type name".to_owned()),
        ));
    }

    Type::from_name(name)
        .map(Value::Type)
        .ok_or_else(|| (start, SourceErrorKind::UnknownType(name.to_owned())))
}

fn read_optional(cursor: &mut Cursor<'_>, field: &'static FieldSpec) -> Value {
    let mut probe = cursor.clone();

    if !probe.eat(".") {
        return default_value(field);
    }

    let name = probe.take_while(is_name_char);

    let value = match field.kind {
        FieldKind::Rounding => RoundingMode::from_name(name)
            .filter(|mode| *mode != RoundingMode::None)
            .map(Value::Rounding),
        FieldKind::Bool if name == field.name => Some(Value::Flag(true)),
        FieldKind::Type
        | FieldKind::Bool
        | FieldKind::Opcode
        | FieldKind::Reserved
        | FieldKind::Gpr
        | FieldKind::Predicate
        | FieldKind::Immediate => None,
    };

    let Some(value) = value else {
        return default_value(field);
    };

    *cursor = probe;

    value
}

fn default_value(field: &FieldSpec) -> Value {
    if field.kind == FieldKind::Bool {
        Value::Flag(false)
    } else {
        Value::Rounding(RoundingMode::None)
    }
}

fn read_value(
    cursor: &mut Cursor<'_>,
    field: &'static FieldSpec,
) -> Result<Value, Mismatch> {
    match field.kind {
        FieldKind::Gpr => read_gpr(cursor),
        FieldKind::Predicate => read_predicate(cursor),
        FieldKind::Immediate => read_immediate(cursor),
        FieldKind::Type => read_type(cursor),
        FieldKind::Rounding => {
            let start = cursor.pos();
            let name = cursor.take_while(is_name_char);

            RoundingMode::from_name(name)
                .map(Value::Rounding)
                .ok_or_else(|| {
                    (start, SourceErrorKind::UnknownModifier(name.to_owned()))
                })
        }
        FieldKind::Bool => {
            let start = cursor.pos();
            let name = cursor.take_while(is_name_char);

            match name {
                "true" => Ok(Value::Flag(true)),
                "false" => Ok(Value::Flag(false)),
                _ => Err((
                    start,
                    SourceErrorKind::Expected(
                        "\"true\" or \"false\"".to_owned(),
                    ),
                )),
            }
        }
        FieldKind::Opcode | FieldKind::Reserved => Err((
            cursor.pos(),
            SourceErrorKind::Expected("an operand".to_owned()),
        )),
    }
}

fn read_gpr(cursor: &mut Cursor<'_>) -> Result<Value, Mismatch> {
    let start = cursor.pos();
    let token = cursor.take_while(is_operand_char);
    let digits = token.strip_prefix('r');

    let index = digits
        .filter(|digits| {
            !digits.is_empty()
                && digits.bytes().all(|byte| byte.is_ascii_digit())
        })
        .and_then(|digits| digits.parse::<usize>().ok());

    let Some(index) = index else {
        return Err((
            start,
            SourceErrorKind::InvalidRegister(token.to_owned()),
        ));
    };

    if index >= GPR_COUNT {
        return Err((
            start,
            SourceErrorKind::RegisterOutOfRange(token.to_owned()),
        ));
    }

    Ok(Value::Gpr(index))
}

/// Reads a predicate operand: p0 to p6, or pt.
fn read_predicate(cursor: &mut Cursor<'_>) -> Result<Value, Mismatch> {
    let start = cursor.pos();
    let token = cursor.take_while(is_operand_char);

    if token == "pt" {
        return Ok(Value::Predicate(PREDICATE_TRUE));
    }

    let index = token
        .strip_prefix('p')
        .filter(|digits| {
            !digits.is_empty()
                && digits.bytes().all(|byte| byte.is_ascii_digit())
        })
        .and_then(|digits| digits.parse::<usize>().ok());

    let Some(index) = index else {
        return Err((
            start,
            SourceErrorKind::InvalidRegister(token.to_owned()),
        ));
    };

    // The numeric names end before `pt`, which carries the last code.
    if index >= PREDICATE_TRUE {
        return Err((
            start,
            SourceErrorKind::RegisterOutOfRange(token.to_owned()),
        ));
    }

    Ok(Value::Predicate(index))
}

fn read_immediate(cursor: &mut Cursor<'_>) -> Result<Value, Mismatch> {
    let start = cursor.pos();
    let token = cursor.take_while(is_operand_char);

    immediate(token)
        .map(Value::Immediate)
        .map_err(|kind| (start, kind))
}

/// The value the immediate text `token` states: a decimal from -2147483648 to
/// 4294967295, whose negative values stand as their low 32 bits, or a `0x`
/// hexadecimal from 0 to 4294967295.
fn immediate(token: &str) -> Result<u32, SourceErrorKind> {
    if let Some(digits) = token.strip_prefix("0x") {
        let hexadecimal = !digits.is_empty()
            && digits.bytes().all(|byte| byte.is_ascii_hexdigit());

        if !hexadecimal {
            return Err(SourceErrorKind::InvalidImmediate(token.to_owned()));
        }

        return u32::from_str_radix(digits, 16).map_err(|_| {
            SourceErrorKind::ImmediateOutOfRange(token.to_owned())
        });
    }

    let (negative, digits) = token
        .strip_prefix('-')
        .map_or((false, token), |digits| (true, digits));
    let decimal =
        !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());

    if !decimal {
        return Err(SourceErrorKind::InvalidImmediate(token.to_owned()));
    }

    let magnitude = digits
        .parse::<u32>()
        .map_err(|_| SourceErrorKind::ImmediateOutOfRange(token.to_owned()))?;

    if !negative {
        return Ok(magnitude);
    }

    if magnitude > i32::MIN.unsigned_abs() {
        return Err(SourceErrorKind::ImmediateOutOfRange(token.to_owned()));
    }

    Ok(0_u32.wrapping_sub(magnitude))
}

fn write_modifier(text: &mut String, field: &FieldSpec, value: Value) {
    match (field.kind, value) {
        (FieldKind::Type, Value::Type(kind)) => text.push_str(kind.name()),
        (FieldKind::Rounding, Value::Rounding(mode))
            if mode != RoundingMode::None =>
        {
            text.push('.');
            text.push_str(mode.name());
        }
        (FieldKind::Bool, Value::Flag(true)) => {
            text.push('.');
            text.push_str(field.name);
        }
        _ => {}
    }
}

fn write_operand(text: &mut String, value: Value) {
    match value {
        Value::Type(kind) => text.push_str(kind.name()),
        Value::Rounding(mode) => text.push_str(mode.name()),
        Value::Flag(true) => text.push_str("true"),
        Value::Flag(false) => text.push_str("false"),
        Value::Gpr(index) => {
            text.push('r');
            text.push_str(&index.to_string());
        }
        Value::Predicate(index) if index == PREDICATE_TRUE => {
            text.push_str("pt");
        }
        Value::Predicate(index) => {
            text.push('p');
            text.push_str(&index.to_string());
        }
        Value::Immediate(immediate) => {
            let _ = write!(text, "0x{immediate:08x}");
        }
    }
}

/// The text from `cursor` to the end of the line, with trailing blanks
/// removed and a leading comma kept.
fn trailing_text<'a>(cursor: &Cursor<'a>) -> &'a str {
    cursor.rest().trim_end()
}

const fn is_name_char(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}

const fn is_operand_char(character: char) -> bool {
    !matches!(character, ' ' | '\t' | ',')
}

#[cfg(test)]
mod test;
