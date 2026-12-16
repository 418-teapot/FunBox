//! Diagnostic expectation parser and matcher for `--verify-diagnostics`.

#[cfg(test)]
mod test;

const DIRECTIVE: &str = "expected-error";

/// One parsed `# expected-error` expectation from an assembly source file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExpectedDiagnostic {
    /// 1-based line number where the directive appeared.
    pub source_line: usize,
    /// 1-based line number where the diagnostic is expected.
    pub target_line: usize,
    /// Expected diagnostic substring inside `{{...}}`.
    pub message: String,
}

/// Parses `# expected-error[@±N] {{<msg>}}` expectations from `source`.
///
/// # Errors
///
/// Returns an error if any directive is malformed or if no expectations are
/// found.
pub fn parse_expectations(
    source: &str,
) -> Result<Vec<ExpectedDiagnostic>, String> {
    let mut expectations = Vec::new();

    for (index, line) in source.lines().enumerate() {
        let line_num = index + 1;
        let Some((_, comment)) = line.split_once('#') else {
            continue;
        };
        let Some(after) = find_directive_token(comment) else {
            continue;
        };
        let (target_line, rest) = parse_offset(line_num, after)?;
        let message = parse_message(line_num, rest)?;
        expectations.push(ExpectedDiagnostic {
            source_line: line_num,
            target_line,
            message,
        });
    }

    if expectations.is_empty() {
        return Err(format!("no '{DIRECTIVE}' expectations found"));
    }

    Ok(expectations)
}

fn find_directive_token(comment: &str) -> Option<&str> {
    let mut offset = 0;
    while let Some(rel) = comment[offset..].find(DIRECTIVE) {
        let start = offset + rel;
        let end = start + DIRECTIVE.len();
        let preceded_ok = comment[..start]
            .chars()
            .next_back()
            .is_none_or(char::is_whitespace);
        let after = &comment[end..];
        let followed_ok =
            after.is_empty() || after.starts_with(['@', ' ', '\t', '\r', '{']);
        if preceded_ok && followed_ok {
            return Some(after);
        }
        let step = comment[start..].chars().next().map_or(1, char::len_utf8);
        offset = start + step;
    }
    None
}

fn parse_offset(line_num: usize, after: &str) -> Result<(usize, &str), String> {
    if after.is_empty() {
        return Err(format!(
            "line {line_num}: missing '{{{{...}}}}' in {DIRECTIVE}"
        ));
    }
    let Some(after_at) = after.strip_prefix('@') else {
        return Ok((line_num, after));
    };
    let (is_positive, digits_and_rest) =
        if let Some(rest) = after_at.strip_prefix('+') {
            (true, rest)
        } else if let Some(rest) = after_at.strip_prefix('-') {
            (false, rest)
        } else {
            return Err(format!(
                "line {line_num}: expected '+' or '-' after '@' in {DIRECTIVE}"
            ));
        };

    let digits_len = digits_and_rest
        .bytes()
        .take_while(u8::is_ascii_digit)
        .count();
    if digits_len == 0 {
        return Err(format!("line {line_num}: invalid offset in {DIRECTIVE}"));
    }
    let (digits, rest) = digits_and_rest.split_at(digits_len);
    let offset = digits.parse::<usize>().map_err(|_| {
        format!("line {line_num}: invalid offset in {DIRECTIVE}")
    })?;
    if offset == 0 {
        return Err(format!(
            "line {line_num}: {DIRECTIVE} offset must be positive"
        ));
    }

    let target_line = if is_positive {
        line_num.checked_add(offset).ok_or_else(|| {
            format!(
                "line {line_num}: {DIRECTIVE}@+{offset} overflows line number"
            )
        })?
    } else {
        if line_num <= offset {
            return Err(format!(
                "line {line_num}: {DIRECTIVE}@-{offset} refers before line 1"
            ));
        }
        line_num - offset
    };

    Ok((target_line, rest))
}

fn parse_message(line_num: usize, rest: &str) -> Result<String, String> {
    let body = rest.trim_start_matches([' ', '\t', '\r']);
    let Some(after_open) = body.strip_prefix("{{") else {
        return Err(format!(
            "line {line_num}: missing '{{{{...}}}}' in {DIRECTIVE}"
        ));
    };
    let Some((msg, tail)) = after_open.split_once("}}") else {
        return Err(format!(
            "line {line_num}: unterminated '{{{{' in {DIRECTIVE}"
        ));
    };
    if !tail.trim().is_empty() {
        return Err(format!(
            "line {line_num}: unexpected trailing text after '}}}}' in {DIRECTIVE}"
        ));
    }
    if msg.trim().is_empty() {
        return Err(format!("line {line_num}: empty message in {DIRECTIVE}"));
    }
    Ok(msg.to_owned())
}

/// Verifies line-anchored diagnostics against parsed expectations using
/// 1-to-1 greedy substring matching.
///
/// # Errors
///
/// Returns a summary of unmatched expectations and unexpected diagnostics.
pub fn verify_diagnostics(
    expected: &[ExpectedDiagnostic],
    actual: &[(usize, String)],
) -> Result<(), String> {
    let mut used = vec![false; actual.len()];
    let mut unmatched = Vec::new();

    for exp in expected {
        let found = actual.iter().zip(&mut used).find(|((line, msg), seen)| {
            !**seen && *line == exp.target_line && msg.contains(&exp.message)
        });
        if let Some((_, seen)) = found {
            *seen = true;
        } else {
            unmatched.push(exp);
        }
    }

    let unexpected: Vec<&(usize, String)> = actual
        .iter()
        .zip(&used)
        .filter_map(|(item, seen)| (!*seen).then_some(item))
        .collect();

    if unmatched.is_empty() && unexpected.is_empty() {
        return Ok(());
    }

    let mut problems = Vec::new();
    for exp in unmatched {
        problems.push(format!(
            "expected error at line {} not seen: {{{{{}}}}}",
            exp.target_line, exp.message
        ));
    }
    if actual.is_empty() {
        problems.push(
            "no diagnostics emitted (execution succeeded unexpectedly)"
                .to_owned(),
        );
    } else {
        for (line, msg) in unexpected {
            problems
                .push(format!("unexpected diagnostic at line {line}: {msg}"));
        }
    }

    Err(format!(
        "diagnostic verification failed:\n  - {}",
        problems.join("\n  - ")
    ))
}
