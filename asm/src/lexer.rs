//! Hand-written lexer for `FunBox` assembly lines.

use crate::span::Span;

/// Kind of a single lexical token.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TokenKind {
    /// `@`
    At,
    /// `!`
    Bang,
    /// `=`
    Eq,
    /// `,`
    Comma,
    /// `:`
    Colon,
    /// `.`
    Dot,
    /// `[`
    LBracket,
    /// `]`
    RBracket,
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `^`
    Caret,
    /// Contiguous identifier or literal text (`add`, `r1`, `0x10`, `u64`).
    Word(String),
}

/// A lexical token paired with its source [`Span`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Token {
    /// Token classification and payload.
    pub kind: TokenKind,
    /// Source span of the token.
    pub span: Span,
}

const fn punct_kind(ch: char) -> Option<TokenKind> {
    Some(match ch {
        '@' => TokenKind::At,
        '!' => TokenKind::Bang,
        '=' => TokenKind::Eq,
        ',' => TokenKind::Comma,
        ':' => TokenKind::Colon,
        '.' => TokenKind::Dot,
        '[' => TokenKind::LBracket,
        ']' => TokenKind::RBracket,
        '+' => TokenKind::Plus,
        '-' => TokenKind::Minus,
        '^' => TokenKind::Caret,
        _ => return None,
    })
}

const fn is_delimiter(ch: char) -> bool {
    ch.is_whitespace()
        || matches!(
            ch,
            '#' | '@'
                | '!'
                | '='
                | ','
                | ':'
                | '.'
                | '['
                | ']'
                | '+'
                | '-'
                | '^'
        )
}

/// Tokenizes one source line, stripping `#` comments and whitespace.
#[must_use]
pub fn lex_line(line_num: usize, line_text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut chars = line_text.char_indices().peekable();

    while let Some(&(start, ch)) = chars.peek() {
        if ch == '#' {
            break;
        }
        if ch.is_whitespace() {
            chars.next();
            continue;
        }
        if let Some(kind) = punct_kind(ch) {
            chars.next();
            let end = start + ch.len_utf8();
            tokens.push(Token {
                kind,
                span: Span::new(line_num, start, end),
            });
            continue;
        }

        let mut end = start;
        while let Some(&(idx, word_ch)) = chars.peek() {
            if is_delimiter(word_ch) {
                break;
            }
            end = idx + word_ch.len_utf8();
            chars.next();
        }
        tokens.push(Token {
            kind: TokenKind::Word(line_text[start..end].to_owned()),
            span: Span::new(line_num, start, end),
        });
    }

    tokens
}
