//! Hand-written recursive-descent parser for `FunBox` assembly.

use crate::ast::{
    AddressAst, GuardAst, InstAst, Item, LabelDef, OperandAst, Program,
    TypeExpr,
};
use crate::error::{SourceError, SourceErrorKind};
use crate::lexer::{Token, TokenKind, lex_line};
use crate::span::{Span, Spanned};

/// Parses `FunBox` assembly source into a [`Program`] AST.
///
/// # Errors
///
/// Returns a [`SourceError`] if the source violates assembly syntax.
pub fn parse_program(source: &str) -> Result<Program, SourceError> {
    let mut items = Vec::new();

    for (index, line_text) in source.lines().enumerate() {
        let line_num = index + 1;
        let tokens = lex_line(line_num, line_text);
        if tokens.is_empty() {
            continue;
        }

        let code_text = line_text
            .split_once('#')
            .map_or(line_text, |(code, _)| code);

        if matches!(tokens[0].kind, TokenKind::Caret) {
            items.push(Item::Label(parse_label_line(
                line_num, line_text, code_text, &tokens,
            )?));
        } else {
            items.push(Item::Inst(Box::new(parse_instruction_line(
                line_num, line_text, code_text, &tokens,
            )?)));
        }
    }

    Ok(Program { items })
}

/// Whether `name` is a valid `FunBox` label identifier (`[A-Za-z_][A-Za-z0-9_]*`).
pub fn is_label_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn parse_label_line(
    line_num: usize,
    line_text: &str,
    code_text: &str,
    tokens: &[Token],
) -> Result<LabelDef, SourceError> {
    let caret = tokens[0].span;
    let Some(Token {
        kind: TokenKind::Word(name),
        span: name_span,
    }) = tokens.get(1)
    else {
        return Err(SourceError::new(
            caret,
            line_text,
            SourceErrorKind::InvalidLabel("^".to_owned()),
        ));
    };

    if name_span.start != caret.end || !is_label_name(name) {
        return Err(SourceError::new(
            caret,
            line_text,
            SourceErrorKind::InvalidLabel(format!("^{name}")),
        ));
    }

    let Some(Token {
        kind: TokenKind::Colon,
        span: colon_span,
    }) = tokens.get(2)
    else {
        let pos = tokens
            .get(2)
            .map_or(name_span.end, |tok| tok.span.start.min(name_span.end));
        return Err(SourceError::new(
            Span::new(line_num, pos, pos),
            line_text,
            SourceErrorKind::Expected("\":\"".to_owned()),
        ));
    };

    if colon_span.start != name_span.end {
        return Err(SourceError::new(
            Span::new(line_num, name_span.end, name_span.end),
            line_text,
            SourceErrorKind::Expected("\":\"".to_owned()),
        ));
    }

    if let Some(extra) = tokens.get(3) {
        let rest = code_text[extra.span.start..].trim_end_matches([' ', '\t']);
        return Err(SourceError::new(
            extra.span,
            line_text,
            SourceErrorKind::LabelNotStandalone(rest.to_owned()),
        ));
    }

    Ok(LabelDef {
        name: Spanned::new(name.clone(), *name_span),
        span: caret.to(*colon_span),
    })
}

fn parse_instruction_line(
    line_num: usize,
    line_text: &str,
    code_text: &str,
    tokens: &[Token],
) -> Result<InstAst, SourceError> {
    let line_start = tokens[0].span.start;
    let line_end = tokens.last().map_or(line_start, |tok| tok.span.end);
    let mut pos = 0;

    let guard = if matches!(tokens[pos].kind, TokenKind::At) {
        let parsed = parse_guard(line_num, line_text, code_text, tokens)?;
        pos = parsed.1;
        Some(parsed.0)
    } else {
        None
    };

    let mut lhs = Vec::new();
    if let Some(rel_eq) = tokens[pos..]
        .iter()
        .position(|tok| matches!(tok.kind, TokenKind::Eq))
    {
        let eq_idx = pos + rel_eq;
        if eq_idx == pos {
            return Err(SourceError::new(
                tokens[eq_idx].span,
                line_text,
                SourceErrorKind::InvalidRegister(String::new()),
            ));
        }
        lhs = parse_operand_list(line_num, line_text, &tokens[pos..eq_idx])?;
        pos = eq_idx + 1;
    }

    let HeaderParts {
        mnemonic,
        modifiers,
        last_end: last_header_end,
        next_pos,
    } = parse_mnemonic_and_modifiers(
        line_num, line_text, code_text, tokens, pos,
    )?;
    pos = next_pos;

    if let Some(next) = tokens.get(pos)
        && next.span.start == last_header_end
    {
        let rest = code_text[next.span.start..].trim_end_matches([' ', '\t']);
        return Err(SourceError::new(
            next.span,
            line_text,
            SourceErrorKind::TrailingText(rest.to_owned()),
        ));
    }

    let (operands, ty) =
        parse_operands_and_suffix(line_num, line_text, code_text, tokens, pos)?;

    Ok(InstAst {
        guard,
        lhs,
        mnemonic,
        modifiers,
        operands,
        ty,
        span: Span::new(line_num, line_start, line_end),
    })
}

fn parse_guard(
    line_num: usize,
    line_text: &str,
    code_text: &str,
    tokens: &[Token],
) -> Result<(GuardAst, usize), SourceError> {
    let at_span = tokens[0].span;
    let mut pos = 1;
    let mut inverted = false;
    let mut prev_end = at_span.end;

    if let Some(Token {
        kind: TokenKind::Bang,
        span: bang_span,
    }) = tokens.get(pos)
    {
        if bang_span.start != prev_end {
            return Err(SourceError::new(
                Span::new(line_num, prev_end, prev_end),
                line_text,
                SourceErrorKind::InvalidRegister(String::new()),
            ));
        }
        inverted = true;
        prev_end = bang_span.end;
        pos += 1;
    }

    let Some(Token {
        kind: TokenKind::Word(pred_name),
        span: pred_span,
    }) = tokens.get(pos)
    else {
        return Err(SourceError::new(
            Span::new(line_num, prev_end, prev_end),
            line_text,
            SourceErrorKind::InvalidRegister(String::new()),
        ));
    };

    if pred_span.start != prev_end {
        return Err(SourceError::new(
            Span::new(line_num, prev_end, prev_end),
            line_text,
            SourceErrorKind::InvalidRegister(String::new()),
        ));
    }

    pos += 1;
    if let Some(next) = tokens.get(pos)
        && next.span.start == pred_span.end
    {
        let tail = &code_text[pred_span.start..];
        let bad = tail
            .split(|ch: char| ch.is_whitespace())
            .next()
            .unwrap_or(pred_name);
        return Err(SourceError::new(
            *pred_span,
            line_text,
            SourceErrorKind::InvalidRegister(bad.to_owned()),
        ));
    }

    let guard = GuardAst {
        inverted,
        pred: Spanned::new(pred_name.clone(), *pred_span),
        span: at_span.to(*pred_span),
    };
    Ok((guard, pos))
}

struct HeaderParts {
    mnemonic: Spanned<String>,
    modifiers: Vec<Spanned<String>>,
    last_end: usize,
    next_pos: usize,
}

fn parse_mnemonic_and_modifiers(
    line_num: usize,
    line_text: &str,
    code_text: &str,
    tokens: &[Token],
    mut pos: usize,
) -> Result<HeaderParts, SourceError> {
    let Some(tok) = tokens.get(pos) else {
        let eol = code_text.len();
        return Err(SourceError::new(
            Span::new(line_num, eol, eol),
            line_text,
            SourceErrorKind::Expected("an instruction name".to_owned()),
        ));
    };

    let TokenKind::Word(mnemonic_name) = &tok.kind else {
        return Err(SourceError::new(
            tok.span,
            line_text,
            SourceErrorKind::Expected("an instruction name".to_owned()),
        ));
    };
    let mnemonic = Spanned::new(mnemonic_name.clone(), tok.span);
    pos += 1;

    let mut modifiers = Vec::new();
    let mut last_end = mnemonic.span.end;

    while let Some(Token {
        kind: TokenKind::Dot,
        span: dot_span,
    }) = tokens.get(pos)
    {
        if dot_span.start != last_end {
            break;
        }
        pos += 1;
        let Some(Token {
            kind: TokenKind::Word(mod_name),
            span: mod_span,
        }) = tokens.get(pos)
        else {
            return Err(SourceError::new(
                Span::new(line_num, dot_span.end, dot_span.end),
                line_text,
                SourceErrorKind::Expected("a modifier".to_owned()),
            ));
        };
        if mod_span.start != dot_span.end {
            return Err(SourceError::new(
                Span::new(line_num, dot_span.end, dot_span.end),
                line_text,
                SourceErrorKind::Expected("a modifier".to_owned()),
            ));
        }
        modifiers.push(Spanned::new(mod_name.clone(), *mod_span));
        last_end = mod_span.end;
        pos += 1;
    }

    Ok(HeaderParts {
        mnemonic,
        modifiers,
        last_end,
        next_pos: pos,
    })
}

fn parse_operands_and_suffix(
    line_num: usize,
    line_text: &str,
    code_text: &str,
    tokens: &[Token],
    pos: usize,
) -> Result<(Vec<OperandAst>, Option<TypeExpr>), SourceError> {
    let Some(rel_colon) = tokens[pos..]
        .iter()
        .position(|tok| matches!(tok.kind, TokenKind::Colon))
    else {
        let operands = if pos < tokens.len() {
            parse_operand_list(line_num, line_text, &tokens[pos..])?
        } else {
            Vec::new()
        };
        return Ok((operands, None));
    };

    let colon_idx = pos + rel_colon;
    let operands = if colon_idx > pos {
        parse_operand_list(line_num, line_text, &tokens[pos..colon_idx])?
    } else {
        Vec::new()
    };

    let ty_start = colon_idx + 1;
    let Some(ty_tok) = tokens.get(ty_start) else {
        let eol = code_text.len();
        return Err(SourceError::new(
            Span::new(line_num, eol, eol),
            line_text,
            SourceErrorKind::Expected("a type name".to_owned()),
        ));
    };

    let TokenKind::Word(ty_name) = &ty_tok.kind else {
        return Err(SourceError::new(
            ty_tok.span,
            line_text,
            SourceErrorKind::Expected("a type name".to_owned()),
        ));
    };
    let ty = TypeExpr::Named(Spanned::new(ty_name.clone(), ty_tok.span));

    if let Some(extra) = tokens.get(ty_start + 1) {
        let rest = code_text[extra.span.start..].trim_end_matches([' ', '\t']);
        return Err(SourceError::new(
            extra.span,
            line_text,
            SourceErrorKind::TrailingText(rest.to_owned()),
        ));
    }

    Ok((operands, Some(ty)))
}

fn parse_operand_list(
    line_num: usize,
    line_text: &str,
    tokens: &[Token],
) -> Result<Vec<OperandAst>, SourceError> {
    let mut operands = Vec::new();
    let mut pos = 0;

    while pos < tokens.len() {
        let (operand, next_pos) =
            parse_operand(line_num, line_text, tokens, pos)?;
        operands.push(operand);
        pos = next_pos;

        if pos >= tokens.len() {
            break;
        }
        if !matches!(tokens[pos].kind, TokenKind::Comma) {
            return Err(SourceError::new(
                tokens[pos].span,
                line_text,
                SourceErrorKind::MissingComma,
            ));
        }
        let comma_span = tokens[pos].span;
        pos += 1;
        if pos >= tokens.len() {
            return Err(SourceError::new(
                Span::new(line_num, comma_span.end, comma_span.end),
                line_text,
                SourceErrorKind::MissingOperand,
            ));
        }
    }

    Ok(operands)
}

fn parse_operand(
    line_num: usize,
    line_text: &str,
    tokens: &[Token],
    pos: usize,
) -> Result<(OperandAst, usize), SourceError> {
    match &tokens[pos].kind {
        TokenKind::Caret => parse_label_operand(tokens, pos, line_text),
        TokenKind::LBracket => Err(SourceError::new(
            tokens[pos].span,
            line_text,
            SourceErrorKind::Expected("an address space".to_owned()),
        )),
        TokenKind::Word(word) => {
            let word_span = tokens[pos].span;
            if let Some(Token {
                kind: TokenKind::LBracket,
                span: bracket_span,
            }) = tokens.get(pos + 1)
            {
                if bracket_span.start == word_span.end {
                    return parse_address_operand(
                        line_num,
                        line_text,
                        tokens,
                        pos,
                        &Spanned::new(word.clone(), word_span),
                    );
                }
                return Err(SourceError::new(
                    *bracket_span,
                    line_text,
                    SourceErrorKind::Expected("\"[\"".to_owned()),
                ));
            }
            Ok((
                OperandAst::Atom(Spanned::new(word.clone(), word_span)),
                pos + 1,
            ))
        }
        TokenKind::Minus => {
            let minus_span = tokens[pos].span;
            if let Some(Token {
                kind: TokenKind::Word(digits),
                span: num_span,
            }) = tokens.get(pos + 1)
                && num_span.start == minus_span.end
            {
                return Ok((
                    OperandAst::Atom(Spanned::new(
                        format!("-{digits}"),
                        minus_span.to(*num_span),
                    )),
                    pos + 2,
                ));
            }
            Err(SourceError::new(
                minus_span,
                line_text,
                SourceErrorKind::InvalidImmediate("-".to_owned()),
            ))
        }
        TokenKind::Comma => Err(SourceError::new(
            tokens[pos].span,
            line_text,
            SourceErrorKind::MissingOperand,
        )),
        _ => Err(SourceError::new(
            tokens[pos].span,
            line_text,
            SourceErrorKind::Expected("an operand".to_owned()),
        )),
    }
}

fn parse_label_operand(
    tokens: &[Token],
    pos: usize,
    line_text: &str,
) -> Result<(OperandAst, usize), SourceError> {
    let caret_span = tokens[pos].span;
    if let Some(Token {
        kind: TokenKind::Word(name),
        span: name_span,
    }) = tokens.get(pos + 1)
        && name_span.start == caret_span.end
    {
        let has_attached_junk = tokens.get(pos + 2).is_some_and(|next| {
            next.span.start == name_span.end
                && !matches!(next.kind, TokenKind::Comma | TokenKind::Colon)
        });
        if !has_attached_junk {
            return Ok((
                OperandAst::Label(Spanned::new(
                    name.clone(),
                    caret_span.to(*name_span),
                )),
                pos + 2,
            ));
        }
    }

    let mut end = caret_span.end;
    let mut idx = pos + 1;
    while let Some(tok) = tokens.get(idx) {
        if tok.span.start != end
            || matches!(tok.kind, TokenKind::Comma | TokenKind::Colon)
        {
            break;
        }
        end = tok.span.end;
        idx += 1;
    }
    let raw = line_text
        .get(caret_span.start..end)
        .unwrap_or("^")
        .to_owned();
    Err(SourceError::new(
        Span::new(caret_span.line, caret_span.start, end),
        line_text,
        SourceErrorKind::InvalidLabel(raw),
    ))
}

fn parse_address_operand(
    line_num: usize,
    line_text: &str,
    tokens: &[Token],
    pos: usize,
    space: &Spanned<String>,
) -> Result<(OperandAst, usize), SourceError> {
    let lbracket = tokens[pos + 1].span;
    let mut cur = pos + 2;

    let Some(Token {
        kind: TokenKind::Word(base_name),
        span: base_span,
    }) = tokens.get(cur)
    else {
        let span = tokens.get(cur).map_or_else(
            || Span::new(line_num, lbracket.end, lbracket.end),
            |t| t.span,
        );
        return Err(SourceError::new(
            span,
            line_text,
            SourceErrorKind::InvalidRegister(String::new()),
        ));
    };
    let base = Spanned::new(base_name.clone(), *base_span);
    cur += 1;

    let Some(tok) = tokens.get(cur) else {
        return Err(SourceError::new(
            Span::new(line_num, base.span.end, base.span.end),
            line_text,
            SourceErrorKind::Expected("\"]\"".to_owned()),
        ));
    };

    if tok.kind == TokenKind::RBracket {
        return Ok((
            OperandAst::Addr(AddressAst {
                space: space.clone(),
                base,
                offset: None,
                span: space.span.to(tok.span),
            }),
            cur + 1,
        ));
    }

    let sign_char = match tok.kind {
        TokenKind::Plus => '+',
        TokenKind::Minus => '-',
        _ => {
            return Err(SourceError::new(
                tok.span,
                line_text,
                SourceErrorKind::Expected("\"+\", \"-\" or \"]\"".to_owned()),
            ));
        }
    };
    let sign_span = tok.span;
    cur += 1;

    let Some(Token {
        kind: TokenKind::Word(off_word),
        span: off_span,
    }) = tokens.get(cur)
    else {
        let span = tokens.get(cur).map_or_else(
            || Span::new(line_num, sign_span.end, sign_span.end),
            |t| t.span,
        );
        return Err(SourceError::new(
            span,
            line_text,
            SourceErrorKind::Expected("an offset".to_owned()),
        ));
    };
    let offset = Some(Spanned::new(
        format!("{sign_char}{off_word}"),
        sign_span.to(*off_span),
    ));
    cur += 1;

    let Some(Token {
        kind: TokenKind::RBracket,
        span: rbracket_span,
    }) = tokens.get(cur)
    else {
        let span = tokens.get(cur).map_or_else(
            || Span::new(line_num, off_span.end, off_span.end),
            |t| t.span,
        );
        return Err(SourceError::new(
            span,
            line_text,
            SourceErrorKind::Expected("\"]\"".to_owned()),
        ));
    };

    Ok((
        OperandAst::Addr(AddressAst {
            space: space.clone(),
            base,
            offset,
            span: space.span.to(*rbracket_span),
        }),
        cur + 1,
    ))
}
