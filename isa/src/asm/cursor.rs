//! Reading one line of assembly text, and saying where it stands.

/// A position in one line of text, which is also an offset into that line.
#[derive(Clone)]
pub(super) struct Cursor<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> Cursor<'a> {
    pub(super) const fn new(text: &'a str) -> Self {
        Self { text, pos: 0 }
    }

    pub(super) const fn pos(&self) -> usize {
        self.pos
    }

    pub(super) const fn at_end(&self) -> bool {
        self.pos >= self.text.len()
    }

    pub(super) fn rest(&self) -> &'a str {
        &self.text[self.pos..]
    }

    pub(super) fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    pub(super) fn bump(&mut self) -> Option<char> {
        let character = self.peek()?;
        self.pos += character.len_utf8();

        Some(character)
    }

    pub(super) fn eat(&mut self, literal: &str) -> bool {
        if self.rest().starts_with(literal) {
            self.pos += literal.len();

            true
        } else {
            false
        }
    }

    pub(super) fn take_while(
        &mut self,
        accept: impl Fn(char) -> bool,
    ) -> &'a str {
        let start = self.pos;

        while let Some(character) = self.peek() {
            if !accept(character) {
                break;
            }

            self.bump();
        }

        &self.text[start..self.pos]
    }

    pub(super) fn skip_blanks(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t')) {
            self.pos += 1;
        }
    }
}
