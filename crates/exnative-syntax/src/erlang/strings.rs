//! Ordinary Erlang strings interpret escapes. Triple-quoted strings
//! preserve them and strip the exact indentation of the closing line.
//! Validate while lexing, including unused forms, then emit only the
//! characters needed when the parser consumes a string expression.
use super::{Parser, Result, Term, Token};

pub(super) fn scan(input: &str, mut emit: impl FnMut(char)) -> Result<usize> {
    let quotes = input.bytes().take_while(|c| *c == b'"').count();
    if quotes >= 3 {
        return multiline(input, &input[..quotes], emit);
    }
    let mut chars = input.char_indices().skip(1);
    while let Some((offset, ch)) = chars.next() {
        match ch {
            '"' => return Ok(offset + 1),
            '\n' => break,
            '\\' => emit(match chars.next().map(|(_, c)| c) {
                Some('b') => '\x08',
                Some('d') => '\x7f',
                Some('e') => '\x1b',
                Some('f') => '\x0c',
                Some('n') => '\n',
                Some('r') => '\r',
                Some('s') => ' ',
                Some('t') => '\t',
                Some('v') => '\x0b',
                Some(c @ ('\\' | '"' | '\'')) => c,
                _ => return Err("unsupported Erlang string escape".into()),
            }),
            _ => emit(ch),
        }
    }
    Err("unterminated Erlang string".into())
}

fn multiline(input: &str, marker: &str, mut emit: impl FnMut(char)) -> Result<usize> {
    let unterminated = || "unterminated multiline Erlang string".to_owned();
    let (opening, body) = input[marker.len()..]
        .split_once('\n')
        .ok_or_else(unterminated)?;
    if !opening.trim_matches([' ', '\t', '\r']).is_empty() {
        return Err("expected whitespace after multiline Erlang string delimiter".into());
    }
    let mut start = 0;
    for line in body.split_inclusive('\n') {
        let text = line.trim_start_matches([' ', '\t']);
        if text.starts_with(marker) {
            let indent = &line[..line.len() - text.len()];
            let raw = &body[..start];
            let content = raw
                .strip_suffix("\r\n")
                .or_else(|| raw.strip_suffix('\n'))
                .unwrap_or(raw);
            for part in content.split_inclusive('\n') {
                let value = if matches!(part, "\n" | "\r\n") {
                    part
                } else {
                    part.strip_prefix(indent)
                        .ok_or("invalid multiline Erlang string indentation")?
                };
                value.chars().for_each(&mut emit);
            }
            return Ok(input.len() - body.len() + start + indent.len() + marker.len());
        }
        start += line.len();
    }
    Err(unterminated())
}

impl<'a> Parser<'a> {
    pub(super) fn string(&mut self, mut token: Token<'a>) -> Result<Term> {
        let mut data = Vec::new();
        loop {
            scan(token.text, |ch| data.push(Term::int(ch as i64))).map_err(|e| token.error(e))?;
            if !self.peek().text.starts_with('"') {
                return Ok(Term::list(data));
            }
            token = self.take()?;
        }
    }
}
