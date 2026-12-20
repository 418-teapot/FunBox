//! Splitting, reading and writing the assembly templates of the formats.

use std::fmt::Write as _;

use crate::registers::{is_reserved_gpr_name, is_reserved_predicate_name};
use crate::value::offset_bounds;
use crate::{
    AccessWidth, AddressSpace, CachePolicy, Condition, ElementKind,
    ElementSpec, Extension, FieldKind, FieldSpec, GPR_COUNT, Instruction,
    InstructionSpec, Operation, PREDICATE_TRUE, RoundingMode, Type, Value,
    WordBuilder,
};

use super::cursor::Cursor;
use super::error::SourceErrorKind;

const NAME: &str = "name";

#[derive(Clone, Copy, Debug)]
struct ParsedCondition<'a> {
    position: usize,
    name: &'a str,
    is_float_name: bool,
}

/// What a template asks the text for at one position.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Piece {
    Literal(&'static str),
    Blank,
    Name,
    Field(&'static FieldSpec),
    Element(&'static ElementSpec),
}

#[derive(Clone, Copy, Debug)]
enum Operand {
    Field(&'static FieldSpec),
    Element(&'static ElementSpec),
}

#[derive(Clone, Debug)]
pub(super) struct BranchTarget {
    pub(super) label: String,
    pub(super) position: usize,
}

#[derive(Clone, Debug)]
pub(super) struct Mismatch {
    pub(super) progress: usize,
    pub(super) position: usize,
    pub(super) kind: SourceErrorKind,
}

impl Mismatch {
    pub(super) const fn at(position: usize, kind: SourceErrorKind) -> Self {
        Self {
            progress: position,
            position,
            kind,
        }
    }

    pub(super) const fn deferred(
        progress: usize,
        position: usize,
        kind: SourceErrorKind,
    ) -> Self {
        Self {
            progress,
            position,
            kind,
        }
    }
}

/// The template of one format, split into the parts the tools need.
#[derive(Debug)]
pub(super) struct Template {
    spec: &'static InstructionSpec,
    pieces: Vec<Piece>,
    lhs_start: usize,
    name: usize,
    /// Index of the first [`Piece::Blank`] after `{name}`: the place the
    /// operands start at.
    split: usize,
    lhs: Option<Operand>,
    operands: Vec<Operand>,
    suffix: Option<Operand>,
    lead: Option<&'static FieldSpec>,
    lead_inv: Option<&'static FieldSpec>,
}

impl Template {
    /// Splits the assembly template of the format of `spec`.
    ///
    /// # Panics
    ///
    /// Panics if the template of `spec` names a field the format lacks, names
    /// a field twice, names a field that carries no operand, such as the
    /// opcode or a reserved field, or separates its operands with anything
    /// but commas. The tests of the formats hold the templates of the ISA to
    /// this shape.
    pub(super) fn new(spec: &'static InstructionSpec) -> Self {
        let pieces = split(spec);
        let (name, split) = halves(spec, &pieces);
        let (lead, lhs_start) = lead_of(spec, &pieces[..name]);
        let lead_inv = lead.and_then(|_| spec.field("pred_inv"));
        let lhs = lhs_of(spec, &pieces[lhs_start..name]);
        let (operands_end, suffix) = suffix_of(&pieces[split..], split);
        let mut seen: Vec<&'static str> = Vec::new();
        let mut operands: Vec<Operand> = Vec::new();
        let mut commas = 0;

        for (index, piece) in pieces.iter().enumerate() {
            match *piece {
                Piece::Field(field) => {
                    assert!(
                        !spec.format.elements.iter().any(|element| element
                            .kind
                            .fields()
                            .iter()
                            .any(|(label, _)| *label == field.name)),
                        "the template of {} names the field {:?} apart from its \
                         element",
                        spec.name,
                        field.name
                    );
                    assert_once(spec, &mut seen, field.name);

                    if index >= split && index < operands_end {
                        operands.push(Operand::Field(field));
                    }
                }
                Piece::Element(element) => {
                    assert!(
                        index < name || index >= split,
                        "the template of {} states the element {:?} as a \
                         modifier",
                        spec.name,
                        element.label
                    );
                    check_element(spec, element, &mut seen);

                    if index >= split && index < operands_end {
                        operands.push(Operand::Element(element));
                    }
                }
                Piece::Literal(literal)
                    if index >= split && index < operands_end =>
                {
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

        if let Some(inv) = lead_inv {
            assert!(
                inv.kind == FieldKind::Bool,
                "the template of {} expects {:?} to carry Bool, not {:?}",
                spec.name,
                inv.name,
                inv.kind
            );
            assert_once(spec, &mut seen, inv.name);
        }

        for element in spec.format.elements {
            assert!(
                seen.contains(&element.label),
                "the template of {} leaves the element {:?} out",
                spec.name,
                element.label
            );
        }

        for field in spec.format.fields {
            assert!(
                !field.needs_value() || seen.contains(&field.name),
                "the template of {} leaves the field {:?} out",
                spec.name,
                field.name
            );
        }

        Self {
            spec,
            pieces,
            lhs_start,
            name,
            split,
            lhs,
            operands,
            suffix,
            lead,
            lead_inv,
        }
    }

    /// The instruction this template states the assembly of.
    pub(super) const fn spec(&self) -> &'static InstructionSpec {
        self.spec
    }

    pub(super) const fn has_lead(&self) -> bool {
        self.lead.is_some()
    }

    pub(super) fn read_after_lead(
        &self,
        cursor: &mut Cursor<'_>,
        lead_value: Option<(Value, bool)>,
    ) -> Result<(Instruction, Option<BranchTarget>), Mismatch> {
        let mut builder = self.spec.builder();
        let mut parsed_cond: Option<ParsedCondition<'_>> = None;
        let mut branch_target: Option<BranchTarget> = None;

        if let Some(field) = self.lead {
            let (value, inv) =
                lead_value.unwrap_or((Value::Predicate(PREDICATE_TRUE), false));
            builder = set(builder, field.name, value)?;
            if let Some(inv_field) = self.lead_inv {
                builder = set(builder, inv_field.name, Value::Flag(inv))?;
            }
        }

        if let Some(lhs) = self.lhs {
            builder =
                self.read_operand(cursor, lhs, builder, &mut branch_target)?;
            cursor.skip_blanks();
            read_literal(cursor, "=")?;
            cursor.skip_blanks();
        }

        for piece in &self.pieces[self.name..self.split] {
            match *piece {
                Piece::Literal(literal) => read_literal(cursor, literal)?,
                Piece::Blank => cursor.skip_blanks(),
                Piece::Name => read_literal(cursor, self.spec.name)?,
                Piece::Field(field) => {
                    if field.kind == FieldKind::Condition {
                        let (parsed, cond) = read_condition(cursor)?;
                        parsed_cond = Some(parsed);
                        builder =
                            set(builder, field.name, Value::Condition(cond))?;
                    } else {
                        let value =
                            read_modifier(cursor, self.spec.operation, field)?;
                        builder = set(builder, field.name, value)?;
                    }
                }
                Piece::Element(element) => {
                    builder =
                        read_element(self.spec, cursor, element, builder)?;
                }
            }
        }

        let instruction = self.read_operands(
            cursor,
            builder,
            parsed_cond,
            &mut branch_target,
        )?;
        Ok((instruction, branch_target))
    }

    fn read_operand(
        &self,
        cursor: &mut Cursor<'_>,
        operand: Operand,
        builder: WordBuilder,
        branch_target: &mut Option<BranchTarget>,
    ) -> Result<WordBuilder, Mismatch> {
        match operand {
            Operand::Field(field) => {
                if self.spec.operation == Operation::Br
                    && field.kind == FieldKind::Offset
                {
                    let target = read_branch_label(cursor)?;
                    *branch_target = Some(target);
                    return set(builder, field.name, Value::Offset(0));
                }
                set(builder, field.name, read_value(cursor, field)?)
            }
            Operand::Element(element) => {
                read_element(self.spec, cursor, element, builder)
            }
        }
    }

    fn read_operands(
        &self,
        cursor: &mut Cursor<'_>,
        mut builder: WordBuilder,
        parsed_cond: Option<ParsedCondition<'_>>,
        branch_target: &mut Option<BranchTarget>,
    ) -> Result<Instruction, Mismatch> {
        if let Some(character) = cursor.peek()
            && !character.is_whitespace()
        {
            let start = cursor.pos();

            if cursor.eat(".") {
                let name = cursor.take_while(is_name_char);

                return Err(Mismatch::at(
                    start,
                    SourceErrorKind::UnknownModifier(format!(".{name}")),
                ));
            }

            let rest = trailing_text(cursor);

            return Err(Mismatch::at(
                start,
                SourceErrorKind::TrailingText(rest.to_owned()),
            ));
        }

        for (index, operand) in self.operands.iter().copied().enumerate() {
            cursor.skip_blanks();

            if index > 0 {
                let comma = cursor.eat(",");
                let position = cursor.pos();

                if cursor.at_end() {
                    return Err(Mismatch::at(
                        position,
                        SourceErrorKind::MissingOperand,
                    ));
                }

                if !comma {
                    return Err(Mismatch::at(
                        position,
                        SourceErrorKind::MissingComma,
                    ));
                }

                cursor.skip_blanks();
            }

            if cursor.at_end() {
                return Err(Mismatch::at(
                    cursor.pos(),
                    SourceErrorKind::MissingOperand,
                ));
            }

            builder =
                self.read_operand(cursor, operand, builder, branch_target)?;
        }

        let mut suffix_pos = None;
        if let Some(suffix) = self.suffix {
            cursor.skip_blanks();
            read_literal(cursor, ":")?;
            cursor.skip_blanks();
            suffix_pos = Some(cursor.pos());
            builder =
                self.read_operand(cursor, suffix, builder, branch_target)?;
        }

        cursor.skip_blanks();

        if !cursor.at_end() {
            let start = cursor.pos();
            let rest = trailing_text(cursor);

            return Err(Mismatch::at(
                start,
                SourceErrorKind::TrailingText(rest.to_owned()),
            ));
        }

        let instruction = builder.build().map_err(|error| {
            Mismatch::at(0, SourceErrorKind::Encoding(error))
        })?;

        if self.spec.operation == Operation::Cmp
            && let Some(kind) = instruction.type_of("type")
        {
            let type_pos = suffix_pos.unwrap_or(0);
            if !kind.is_integer() && !kind.is_float() {
                return Err(Mismatch::at(
                    type_pos,
                    SourceErrorKind::UnsupportedType(kind.name().to_owned()),
                ));
            }
            if let Some(cond) = parsed_cond {
                let valid = if kind.is_integer() {
                    !cond.is_float_name
                } else {
                    kind.is_float() && cond.is_float_name
                };
                if !valid {
                    return Err(Mismatch::deferred(
                        type_pos,
                        cond.position,
                        SourceErrorKind::UnsupportedCondition(
                            cond.name.to_owned(),
                        ),
                    ));
                }
            }
        }

        Ok(instruction)
    }

    /// Writes the canonical text of `instruction`.
    pub(super) fn write(&self, instruction: &Instruction) -> String {
        self.write_with_branch_label(instruction, None)
    }

    /// Writes the text of `instruction`, replacing an `Offset` operand with
    /// `branch_label` when provided.
    pub(super) fn write_with_branch_label(
        &self,
        instruction: &Instruction,
        branch_label: Option<&str>,
    ) -> String {
        let mut text = String::new();
        let from = self.lead.map_or(0, |field| {
            if states_predicate(instruction, field, self.lead_inv) {
                0
            } else {
                self.lhs_start
            }
        });

        for (index, piece) in self.pieces.iter().enumerate().skip(from) {
            match *piece {
                Piece::Literal(literal) => text.push_str(literal),
                Piece::Blank => text.push(' '),
                Piece::Name => text.push_str(self.spec.name),
                Piece::Field(field) => {
                    let Some(value) = instruction.value(field.name) else {
                        continue;
                    };

                    if (index >= self.name && index < self.split)
                        || index < self.lhs_start
                    {
                        write_modifier(&mut text, instruction, field, value);
                    } else if field.kind == FieldKind::Offset
                        && let Some(label) = branch_label
                    {
                        text.push_str(label);
                    } else {
                        write_operand(&mut text, value);
                    }
                }
                Piece::Element(element) => {
                    write_element(&mut text, element, instruction);
                }
            }
        }

        text
    }
}

pub(super) fn is_label_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn read_branch_label(
    cursor: &mut Cursor<'_>,
) -> Result<BranchTarget, Mismatch> {
    let start = cursor.pos();
    if !cursor.eat("^") {
        let token = cursor.take_while(is_operand_char);
        if token.is_empty() {
            return Err(Mismatch::at(
                start,
                SourceErrorKind::Expected("a label".to_owned()),
            ));
        }
        return Err(Mismatch::at(
            start,
            SourceErrorKind::InvalidLabel(token.to_owned()),
        ));
    }

    let name = cursor.take_while(is_operand_char);
    if !is_label_name(name) {
        return Err(Mismatch::at(
            start,
            SourceErrorKind::InvalidLabel(format!("^{name}")),
        ));
    }

    Ok(BranchTarget {
        label: name.to_owned(),
        position: start,
    })
}

pub(super) fn read_leading_predicate(
    cursor: &mut Cursor<'_>,
) -> Result<(Value, bool), Mismatch> {
    let inv = cursor.eat("!");
    let value =
        read_predicate_in(cursor, |character| !character.is_whitespace())?;

    Ok((value, inv))
}

fn halves(spec: &'static InstructionSpec, pieces: &[Piece]) -> (usize, usize) {
    let name = pieces
        .iter()
        .position(|piece| *piece == Piece::Name)
        .unwrap_or(pieces.len());

    assert!(
        name < pieces.len(),
        "the template of {} states no mnemonic",
        spec.name
    );

    let split = pieces[name..]
        .iter()
        .position(|piece| *piece == Piece::Blank)
        .map_or(pieces.len(), |offset| name + offset);

    (name, split)
}

fn lead_of(
    spec: &'static InstructionSpec,
    prefix: &[Piece],
) -> (Option<&'static FieldSpec>, usize) {
    if prefix.first() != Some(&Piece::Literal("@")) {
        return (None, 0);
    }

    let lead = match prefix {
        [Piece::Literal("@"), Piece::Field(field), Piece::Blank, ..]
            if field.kind == FieldKind::Predicate =>
        {
            Some(*field)
        }
        _ => None,
    };

    assert!(
        lead.is_some(),
        "the template of {} has an invalid predicate prefix before {{name}}",
        spec.name
    );

    (lead, 3)
}

fn lhs_of(
    spec: &'static InstructionSpec,
    lhs_pieces: &[Piece],
) -> Option<Operand> {
    if lhs_pieces.is_empty() {
        return None;
    }

    let lhs = match lhs_pieces {
        [
            Piece::Field(field),
            Piece::Blank,
            Piece::Literal("="),
            Piece::Blank,
        ] => Some(Operand::Field(field)),
        [
            Piece::Element(element),
            Piece::Blank,
            Piece::Literal("="),
            Piece::Blank,
        ] => Some(Operand::Element(element)),
        _ => None,
    };

    assert!(
        lhs.is_some(),
        "the template of {} has an invalid left-hand side before {{name}}",
        spec.name
    );

    lhs
}

fn suffix_of(tail: &[Piece], split: usize) -> (usize, Option<Operand>) {
    match tail {
        [
            ..,
            Piece::Blank,
            Piece::Literal(":"),
            Piece::Blank,
            Piece::Field(field),
        ] => (split + tail.len() - 4, Some(Operand::Field(field))),
        [
            ..,
            Piece::Blank,
            Piece::Literal(":"),
            Piece::Blank,
            Piece::Element(element),
        ] => (split + tail.len() - 4, Some(Operand::Element(element))),
        _ => (split + tail.len(), None),
    }
}

fn states_predicate(
    instruction: &Instruction,
    field: &FieldSpec,
    inv_field: Option<&FieldSpec>,
) -> bool {
    let inv = inv_field
        .and_then(|inv| instruction.flag_of(inv.name))
        .unwrap_or(false);

    match instruction.value(field.name) {
        Some(Value::Predicate(index)) => index != PREDICATE_TRUE || inv,
        _ => false,
    }
}

fn check_element(
    spec: &'static InstructionSpec,
    element: &'static ElementSpec,
    seen: &mut Vec<&'static str>,
) {
    assert_once(spec, seen, element.label);

    for (label, expected_kind) in element.kind.fields() {
        assert!(
            spec.field(label).is_some(),
            "the element {:?} of {} names the unknown field {label:?}",
            element.label,
            spec.name
        );
        if let Some(field) = spec.field(label) {
            assert!(
                field.kind == expected_kind,
                "the element {:?} of {} expects {label:?} to carry \
                 {expected_kind:?}, not {:?}",
                element.label,
                spec.name,
                field.kind
            );
            if expected_kind == FieldKind::Offset {
                assert!(
                    offset_bounds(field.width()).is_some(),
                    "the offset field {label:?} of {} is {} bits wide",
                    spec.name,
                    field.width()
                );
            }
        }
        assert_once(spec, seen, label);
    }
}

fn assert_once(
    spec: &'static InstructionSpec,
    seen: &mut Vec<&'static str>,
    label: &'static str,
) {
    assert!(
        !seen.contains(&label),
        "the template of {} fills in {label:?} twice",
        spec.name
    );

    seen.push(label);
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
    if let Some(element) = spec
        .format
        .elements
        .iter()
        .find(|element| element.label == label)
    {
        return Piece::Element(element);
    }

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
            return Err(Mismatch::at(
                start + offset,
                SourceErrorKind::Expected(format!("{:?}", &literal[offset..])),
            ));
        }
    }

    Ok(())
}

fn read_modifier(
    cursor: &mut Cursor<'_>,
    operation: Operation,
    field: &'static FieldSpec,
) -> Result<Value, Mismatch> {
    match field.kind {
        FieldKind::Predicate => read_predicate(cursor),
        FieldKind::Space => read_space(cursor, operation).map(Value::Space),
        FieldKind::Cache => read_cache(cursor, operation),
        FieldKind::Type => read_type(cursor),
        FieldKind::Rounding | FieldKind::Bool => {
            Ok(read_optional(cursor, field))
        }
        FieldKind::Opcode
        | FieldKind::Reserved
        | FieldKind::Condition
        | FieldKind::Gpr
        | FieldKind::Immediate
        | FieldKind::Width
        | FieldKind::Extension
        | FieldKind::Offset => Err(Mismatch::at(
            cursor.pos(),
            SourceErrorKind::Expected("a modifier".to_owned()),
        )),
    }
}

fn read_condition<'a>(
    cursor: &mut Cursor<'a>,
) -> Result<(ParsedCondition<'a>, Condition), Mismatch> {
    let position = cursor.pos();
    let name = cursor.take_while(is_name_char);

    if name.is_empty() {
        return Err(Mismatch::at(
            position,
            SourceErrorKind::Expected("a condition".to_owned()),
        ));
    }

    if let Some(cond) = Condition::from_int_name(name) {
        return Ok((
            ParsedCondition {
                position,
                name,
                is_float_name: false,
            },
            cond,
        ));
    }

    if let Some(cond) = Condition::from_float_name(name) {
        return Ok((
            ParsedCondition {
                position,
                name,
                is_float_name: true,
            },
            cond,
        ));
    }

    Err(Mismatch::at(
        position,
        SourceErrorKind::UnknownCondition(name.to_owned()),
    ))
}

fn read_type(cursor: &mut Cursor<'_>) -> Result<Value, Mismatch> {
    let start = cursor.pos();
    let name = cursor.take_while(is_name_char);

    if name.is_empty() {
        return Err(Mismatch::at(
            start,
            SourceErrorKind::Expected("a type name".to_owned()),
        ));
    }

    Type::from_name(name).map(Value::Type).ok_or_else(|| {
        Mismatch::at(start, SourceErrorKind::UnknownType(name.to_owned()))
    })
}

fn read_space(
    cursor: &mut Cursor<'_>,
    operation: Operation,
) -> Result<AddressSpace, Mismatch> {
    let start = cursor.pos();
    let name = cursor.take_while(is_name_char);

    if name.is_empty() {
        return Err(Mismatch::at(
            start,
            SourceErrorKind::Expected("an address space".to_owned()),
        ));
    }

    let space = AddressSpace::from_name(name).ok_or_else(|| {
        Mismatch::at(start, SourceErrorKind::UnknownSpace(name.to_owned()))
    })?;

    if !space.supports(operation) {
        return Err(Mismatch::at(
            start,
            SourceErrorKind::UnsupportedSpace(name.to_owned()),
        ));
    }

    Ok(space)
}

fn read_cache(
    cursor: &mut Cursor<'_>,
    operation: Operation,
) -> Result<Value, Mismatch> {
    let default = CachePolicy::default_for(operation).ok_or_else(|| {
        Mismatch::at(
            cursor.pos(),
            SourceErrorKind::Expected("a cache policy".to_owned()),
        )
    })?;
    let mut probe = cursor.clone();

    if !probe.eat(".") {
        return Ok(Value::Cache(default));
    }

    let name_start = probe.pos();
    let name = probe.take_while(is_name_char);
    let Some(policy) = CachePolicy::from_name(name) else {
        return Ok(Value::Cache(default));
    };

    if !policy.supports(operation) {
        return Err(Mismatch::at(
            name_start,
            SourceErrorKind::UnsupportedCache(name.to_owned()),
        ));
    }

    *cursor = probe;

    Ok(Value::Cache(policy))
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
        | FieldKind::Condition
        | FieldKind::Bool
        | FieldKind::Opcode
        | FieldKind::Reserved
        | FieldKind::Gpr
        | FieldKind::Predicate
        | FieldKind::Immediate
        | FieldKind::Space
        | FieldKind::Width
        | FieldKind::Cache
        | FieldKind::Extension
        | FieldKind::Offset => None,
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
        FieldKind::Gpr => read_gpr(cursor).map(Value::Gpr),
        FieldKind::Predicate => read_predicate(cursor),
        FieldKind::Immediate => read_immediate(cursor),
        FieldKind::Type => read_type(cursor),
        FieldKind::Rounding => {
            let start = cursor.pos();
            let name = cursor.take_while(is_name_char);

            RoundingMode::from_name(name)
                .map(Value::Rounding)
                .ok_or_else(|| {
                    Mismatch::at(
                        start,
                        SourceErrorKind::UnknownModifier(name.to_owned()),
                    )
                })
        }
        FieldKind::Bool => {
            let start = cursor.pos();
            let name = cursor.take_while(is_name_char);

            match name {
                "true" => Ok(Value::Flag(true)),
                "false" => Ok(Value::Flag(false)),
                _ => Err(Mismatch::at(
                    start,
                    SourceErrorKind::Expected(
                        "\"true\" or \"false\"".to_owned(),
                    ),
                )),
            }
        }
        FieldKind::Opcode
        | FieldKind::Reserved
        | FieldKind::Condition
        | FieldKind::Space
        | FieldKind::Cache
        | FieldKind::Width
        | FieldKind::Extension
        | FieldKind::Offset => Err(Mismatch::at(
            cursor.pos(),
            SourceErrorKind::Expected("an operand".to_owned()),
        )),
    }
}

fn read_gpr(cursor: &mut Cursor<'_>) -> Result<usize, Mismatch> {
    read_gpr_in(cursor, is_operand_char)
}

fn read_gpr_in(
    cursor: &mut Cursor<'_>,
    accept: impl Fn(char) -> bool,
) -> Result<usize, Mismatch> {
    let start = cursor.pos();
    let token = cursor.take_while(accept);

    if !is_reserved_gpr_name(token) {
        return Err(Mismatch::at(
            start,
            SourceErrorKind::InvalidRegister(token.to_owned()),
        ));
    }

    let index = token
        .strip_prefix('r')
        .and_then(|digits| digits.parse::<usize>().ok())
        .filter(|index| *index < GPR_COUNT);

    index.ok_or_else(|| {
        Mismatch::at(
            start,
            SourceErrorKind::RegisterOutOfRange(token.to_owned()),
        )
    })
}

/// Reads a predicate operand: p0 to p6, or pt.
fn read_predicate(cursor: &mut Cursor<'_>) -> Result<Value, Mismatch> {
    read_predicate_in(cursor, is_operand_char)
}

fn read_predicate_in(
    cursor: &mut Cursor<'_>,
    accept: impl Fn(char) -> bool,
) -> Result<Value, Mismatch> {
    let start = cursor.pos();
    let token = cursor.take_while(accept);

    if !is_reserved_predicate_name(token) {
        return Err(Mismatch::at(
            start,
            SourceErrorKind::InvalidRegister(token.to_owned()),
        ));
    }

    if token == "pt" {
        return Ok(Value::Predicate(PREDICATE_TRUE));
    }

    // The numeric names end before `pt`, which carries the last code.
    let index = token
        .strip_prefix('p')
        .and_then(|digits| digits.parse::<usize>().ok())
        .filter(|index| *index < PREDICATE_TRUE);

    index.map(Value::Predicate).ok_or_else(|| {
        Mismatch::at(
            start,
            SourceErrorKind::RegisterOutOfRange(token.to_owned()),
        )
    })
}

fn read_immediate(cursor: &mut Cursor<'_>) -> Result<Value, Mismatch> {
    let start = cursor.pos();
    let token = cursor.take_while(is_operand_char);

    immediate(token)
        .map(Value::Immediate)
        .map_err(|kind| Mismatch::at(start, kind))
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

fn read_element(
    spec: &'static InstructionSpec,
    cursor: &mut Cursor<'_>,
    element: &'static ElementSpec,
    builder: WordBuilder,
) -> Result<WordBuilder, Mismatch> {
    match element.kind {
        ElementKind::AccessType { width, extension } => {
            let (width_val, ext_val) = read_access_type(cursor)?;
            let builder = set(builder, width, Value::Width(width_val))?;

            extension.map_or(Ok(builder), |ext_field| {
                set(builder, ext_field, Value::Extension(ext_val))
            })
        }
        ElementKind::Address {
            space,
            base,
            offset,
        } => {
            let bits = spec.field(offset).map_or(0, FieldSpec::width);
            let (space_val, base_val, offset_val) =
                read_address(cursor, spec.operation, bits)?;

            set(
                set(
                    set(builder, space, Value::Space(space_val))?,
                    base,
                    Value::Gpr(base_val),
                )?,
                offset,
                Value::Offset(offset_val),
            )
        }
    }
}

fn read_access_type(
    cursor: &mut Cursor<'_>,
) -> Result<(AccessWidth, Extension), Mismatch> {
    let start = cursor.pos();
    let name = cursor.take_while(is_name_char);

    if name.is_empty() {
        return Err(Mismatch::at(
            start,
            SourceErrorKind::Expected("a type name".to_owned()),
        ));
    }

    access_type(name).map_err(|kind| Mismatch::at(start, kind))
}

fn access_type(
    name: &str,
) -> Result<(AccessWidth, Extension), SourceErrorKind> {
    let Some(kind) = Type::from_name(name) else {
        return Err(SourceErrorKind::UnknownType(name.to_owned()));
    };
    let Some(width) = AccessWidth::from_bits(kind.width()) else {
        return Err(SourceErrorKind::UnsupportedType(name.to_owned()));
    };
    let extension = if kind.signedness() == Some(true) {
        Extension::Sign
    } else {
        Extension::Zero
    };

    Ok((width, extension))
}

fn read_address(
    cursor: &mut Cursor<'_>,
    operation: Operation,
    bits: u32,
) -> Result<(AddressSpace, usize, i32), Mismatch> {
    let space = read_space(cursor, operation)?;

    if !cursor.eat("[") {
        return Err(Mismatch::at(
            cursor.pos(),
            SourceErrorKind::Expected("\"[\"".to_owned()),
        ));
    }

    let base = read_gpr_in(cursor, is_address_char)?;
    let offset = read_offset(cursor, bits)?;

    Ok((space, base, offset))
}

fn read_offset(cursor: &mut Cursor<'_>, bits: u32) -> Result<i32, Mismatch> {
    let start = cursor.pos();

    if cursor.eat("]") {
        return Ok(0);
    }

    let sign = match cursor.peek() {
        Some(sign @ ('+' | '-')) => {
            cursor.bump();

            sign
        }
        _ => {
            return Err(Mismatch::at(
                start,
                SourceErrorKind::Expected("\"+\", \"-\" or \"]\"".to_owned()),
            ));
        }
    };

    let token = cursor.take_while(is_offset_char);

    if token.is_empty() {
        return Err(Mismatch::at(
            cursor.pos(),
            SourceErrorKind::Expected("an offset".to_owned()),
        ));
    }

    let offset = offset_value(token, sign, bits)
        .map_err(|kind| Mismatch::at(start, kind))?;

    if !cursor.eat("]") {
        return Err(Mismatch::at(
            cursor.pos(),
            SourceErrorKind::Expected("\"]\"".to_owned()),
        ));
    }

    Ok(offset)
}

fn offset_value(
    token: &str,
    sign: char,
    bits: u32,
) -> Result<i32, SourceErrorKind> {
    let invalid = || SourceErrorKind::InvalidOffset(format!("{sign}{token}"));
    let Some((min, max)) = offset_bounds(bits) else {
        return Err(invalid());
    };
    let out_of_range = || SourceErrorKind::OffsetOutOfRange {
        text: format!("{sign}{token}"),
        min,
        max,
    };

    let magnitude = if let Some(digits) = token.strip_prefix("0x") {
        let hexadecimal = !digits.is_empty()
            && digits.bytes().all(|byte| byte.is_ascii_hexdigit());

        if !hexadecimal {
            return Err(invalid());
        }

        u64::from_str_radix(digits, 16).map_err(|_| out_of_range())?
    } else {
        let decimal = !token.is_empty()
            && token.bytes().all(|byte| byte.is_ascii_digit());

        if !decimal {
            return Err(invalid());
        }

        token.parse::<u64>().map_err(|_| out_of_range())?
    };

    if sign == '-' {
        if magnitude > u64::from(min.unsigned_abs()) {
            return Err(out_of_range());
        }

        if magnitude == u64::from(i32::MIN.unsigned_abs()) {
            return Ok(i32::MIN);
        }

        let positive = i32::try_from(magnitude).map_err(|_| out_of_range())?;

        return Ok(-positive);
    }

    let value = i32::try_from(magnitude).map_err(|_| out_of_range())?;

    if value > max {
        return Err(out_of_range());
    }

    Ok(value)
}

fn set(
    builder: WordBuilder,
    name: &str,
    value: Value,
) -> Result<WordBuilder, Mismatch> {
    builder
        .set(name, value)
        .map_err(|error| Mismatch::at(0, SourceErrorKind::Encoding(error)))
}

fn write_modifier(
    text: &mut String,
    instruction: &Instruction,
    field: &FieldSpec,
    value: Value,
) {
    let operation = instruction.spec().operation;
    match (field.kind, value) {
        (FieldKind::Type, Value::Type(kind)) => text.push_str(kind.name()),
        (FieldKind::Condition, Value::Condition(cond)) => {
            let name =
                if instruction.type_of("type").is_some_and(Type::is_integer) {
                    cond.int_name().unwrap_or_else(|| cond.float_name())
                } else {
                    cond.float_name()
                };
            text.push_str(name);
        }
        (FieldKind::Space, Value::Space(space)) => text.push_str(space.name()),
        (FieldKind::Predicate, Value::Predicate(index)) => {
            if instruction.flag_of("pred_inv") == Some(true) {
                text.push('!');
            }
            write_predicate(text, index);
        }
        (FieldKind::Cache, Value::Cache(policy))
            if CachePolicy::default_for(operation) != Some(policy) =>
        {
            text.push('.');
            text.push_str(policy.name());
        }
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

fn write_element(
    text: &mut String,
    element: &ElementSpec,
    instruction: &Instruction,
) {
    match element.kind {
        ElementKind::AccessType { width, extension } => {
            let Some(width) = instruction.width_of(width) else {
                return;
            };
            let ext =
                extension.and_then(|field| instruction.extension_of(field));

            if extension.is_some() && ext.is_none() {
                return;
            }

            text.push(if ext == Some(Extension::Sign) {
                's'
            } else {
                'u'
            });
            let _ = write!(text, "{}", width.bits());
        }
        ElementKind::Address {
            space,
            base,
            offset,
        } => {
            let (Some(space), Some(base), Some(offset)) = (
                instruction.space_of(space),
                instruction.gpr_of(base),
                instruction.offset_of(offset),
            ) else {
                return;
            };

            let _ = write!(text, "{}[r{base}", space.name());

            match offset.signum() {
                0 => {}
                1 => {
                    let _ = write!(text, "+{offset}");
                }
                _ => {
                    let _ = write!(text, "-{}", offset.unsigned_abs());
                }
            }

            text.push(']');
        }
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
        Value::Predicate(index) => write_predicate(text, index),
        Value::Immediate(immediate) => {
            let _ = write!(text, "0x{immediate:08x}");
        }
        Value::Offset(offset) => {
            if offset > 0 {
                let _ = write!(text, "+{offset}");
            } else {
                let _ = write!(text, "{offset}");
            }
        }
        Value::Condition(_)
        | Value::Space(_)
        | Value::Width(_)
        | Value::Cache(_)
        | Value::Extension(_) => {}
    }
}

fn write_predicate(text: &mut String, index: usize) {
    if index == PREDICATE_TRUE {
        text.push_str("pt");
    } else {
        text.push('p');
        let _ = write!(text, "{index}");
    }
}

/// The text from `cursor` to the end of the line, with trailing blanks
/// removed and a leading comma kept.
fn trailing_text<'a>(cursor: &Cursor<'a>) -> &'a str {
    cursor.rest().trim_end_matches([' ', '\t'])
}

const fn is_name_char(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}

const fn is_operand_char(character: char) -> bool {
    !matches!(character, ' ' | '\t' | ',' | '=' | ':')
}

const fn is_address_char(character: char) -> bool {
    !matches!(
        character,
        ' ' | '\t' | ',' | '[' | ']' | '+' | '-' | '=' | ':'
    )
}

const fn is_offset_char(character: char) -> bool {
    character.is_ascii_alphanumeric()
}
