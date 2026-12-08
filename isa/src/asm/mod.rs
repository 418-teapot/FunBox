//! Template-driven assembly and disassembly of instructions.

mod cursor;
mod error;
mod template;

#[cfg(test)]
mod test;

use crate::{Instruction, InstructionSpec};

use self::cursor::Cursor;
use self::template::{Template, read_leading_predicate};

pub use self::error::{SourceError, SourceErrorKind};

/// Assembles `source`, which holds one instruction per line.
///
/// # Errors
///
/// Returns a [`SourceError`] that states the line and the column of the text
/// that does not assemble.
pub fn assemble(source: &str) -> Result<Vec<Instruction>, SourceError> {
    let templates: Vec<Template> = crate::INSTRUCTIONS
        .iter()
        .map(|spec| Template::new(spec))
        .collect();
    let mut instructions = Vec::new();

    for (index, line) in source.lines().enumerate() {
        let number = index + 1;
        let text = line.split_once('#').map_or(line, |(text, _)| text);

        if text.trim().is_empty() {
            continue;
        }

        let mut cursor = Cursor::new(text);
        cursor.skip_blanks();

        let lead = if cursor.peek() == Some('@') {
            let at = cursor.pos();
            cursor.bump();

            let value = read_leading_predicate(&mut cursor).map_err(
                |(pos, kind)| SourceError::new(number, text, pos, kind),
            )?;
            cursor.skip_blanks();

            Some((at, value))
        } else {
            None
        };

        let template = find_template(&templates, &cursor)
            .map_err(|(pos, kind)| SourceError::new(number, text, pos, kind))?;

        if let Some((at, _)) = lead
            && !template.has_lead()
        {
            return Err(SourceError::new(
                number,
                text,
                at,
                SourceErrorKind::UnexpectedPredicate(
                    template.spec().name.to_owned(),
                ),
            ));
        }

        let instruction = template
            .read_after_lead(&mut cursor, lead.map(|(_, value)| value))
            .map_err(|(pos, kind)| SourceError::new(number, text, pos, kind))?;

        instructions.push(instruction);
    }

    Ok(instructions)
}

fn find_template<'a>(
    templates: &'a [Template],
    cursor: &Cursor<'_>,
) -> Result<&'a Template, (usize, SourceErrorKind)> {
    let start = cursor.pos();
    let mut probe = cursor.clone();
    let name = probe.take_while(is_name_char);

    if name.is_empty() {
        return Err((
            start,
            SourceErrorKind::Expected("an instruction name".to_owned()),
        ));
    }

    templates
        .iter()
        .find(|template| template.spec().name == name)
        .ok_or_else(|| {
            (start, SourceErrorKind::UnknownInstruction(name.to_owned()))
        })
}

/// The canonical text of `instruction`, which [`assemble`] reads back. An
/// immediate is written as eight lowercase hexadecimal digits.
#[must_use]
pub fn text(instruction: &Instruction) -> String {
    Template::new(instruction.spec()).write(instruction)
}

/// The canonical text of `instructions`, one instruction per line.
#[must_use]
pub fn disassemble(instructions: &[Instruction]) -> String {
    let mut templates: Vec<Template> = Vec::new();
    let mut output = String::new();

    for instruction in instructions {
        let index = template_of(&mut templates, instruction.spec());

        output.push_str(&templates[index].write(instruction));
        output.push('\n');
    }

    output
}

fn template_of(
    templates: &mut Vec<Template>,
    spec: &'static InstructionSpec,
) -> usize {
    if let Some(index) = templates
        .iter()
        .position(|template| std::ptr::eq(template.spec(), spec))
    {
        return index;
    }

    templates.push(Template::new(spec));

    templates.len() - 1
}

const fn is_name_char(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}
