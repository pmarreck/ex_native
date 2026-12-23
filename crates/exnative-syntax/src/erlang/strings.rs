//! Ordinary Erlang strings interpret escapes. Triple-quoted strings
//! preserve them and strip the exact indentation of the closing line.
//! Validate while lexing, including unused forms, then emit only the
//! characters needed when the parser consumes a string expression.
use super::{Parser, Result, Term, Token};

fn parse_escape(rest: &str) -> Result<(usize, char)> {
    let mut chars = rest.char_indices();
    let Some((_, first)) = chars.next() else {
        return Err("unsupported Erlang escape".into());
    };
    let simple = match first {
        'b' => Some('\x08'),
        'd' => Some('\x7f'),
        'e' => Some('\x1b'),
        'f' => Some('\x0c'),
        'n' => Some('\n'),
        'r' => Some('\r'),
        's' => Some(' '),
        't' => Some('\t'),
        'v' => Some('\x0b'),
        _ => None,
    };
    if let Some(ch) = simple {
        return Ok((first.len_utf8(), ch));
    }
    match first {
        '^' => {
            let Some((off, ctrl)) = chars.next() else {
                return Err("unsupported Erlang control escape".into());
            };
            if !ctrl.is_ascii() {
                return Err("unsupported Erlang control escape".into());
            }
            let code = if ctrl == '?' {
                0x7f
            } else {
                (ctrl as u8) & 0x1f
            };
            Ok((off + ctrl.len_utf8(), code as char))
        }
        'x' => {
            if let Some(after) = rest.strip_prefix("x{") {
                let end = after
                    .find('}')
                    .ok_or_else(|| "unterminated Erlang hex escape".to_owned())?;
                let hex = &after[..end];
                if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err("invalid Erlang hex escape".into());
                }
                let code = u32::from_str_radix(hex, 16)
                    .ok()
                    .and_then(char::from_u32)
                    .ok_or_else(|| "invalid Erlang unicode escape".to_owned())?;
                Ok((2 + end + 1, code))
            } else {
                let bytes = rest.as_bytes();
                if bytes.len() < 3 || !bytes[1].is_ascii_hexdigit() || !bytes[2].is_ascii_hexdigit()
                {
                    return Err("invalid Erlang hex escape".into());
                }
                let code = u32::from_str_radix(&rest[1..3], 16)
                    .ok()
                    .and_then(char::from_u32)
                    .ok_or_else(|| "invalid Erlang hex escape".to_owned())?;
                Ok((3, code))
            }
        }
        '0'..='7' => {
            let len = rest
                .bytes()
                .take(3)
                .take_while(|b| matches!(b, b'0'..=b'7'))
                .count();
            let code = u32::from_str_radix(&rest[..len], 8)
                .ok()
                .and_then(char::from_u32)
                .ok_or_else(|| "invalid Erlang octal escape".to_owned())?;
            Ok((len, code))
        }
        c => Ok((c.len_utf8(), c)),
    }
}

pub(super) fn scan_char(input: &str) -> Result<(usize, char)> {
    let rest = input
        .strip_prefix('$')
        .ok_or_else(|| "expected Erlang character literal".to_owned())?;
    let mut chars = rest.chars();
    let Some(first) = chars.next() else {
        return Err("unterminated Erlang character literal".into());
    };
    if first == '\\' {
        let (used, ch) = parse_escape(&rest[1..])?;
        Ok((2 + used, ch))
    } else {
        Ok((1 + first.len_utf8(), first))
    }
}

pub(super) fn scan(input: &str, mut emit: impl FnMut(char)) -> Result<usize> {
    let quotes = input.bytes().take_while(|c| *c == b'"').count();
    if quotes >= 3 {
        return multiline(input, &input[..quotes], emit);
    }
    let mut offset = 1;
    while offset < input.len() {
        let ch = input[offset..].chars().next().expect("non-empty slice");
        match ch {
            '"' => return Ok(offset + 1),
            '\n' => break,
            '\\' => {
                let (used, escaped) = parse_escape(&input[offset + 1..])?;
                emit(escaped);
                offset += 1 + used;
            }
            _ => {
                emit(ch);
                offset += ch.len_utf8();
            }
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
    pub(super) fn char_literal(&self, token: Token<'a>) -> Result<Term> {
        let (_, ch) = scan_char(token.text).map_err(|e| token.error(e))?;
        Ok(Term::int(ch as i64))
    }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_erlang_char_literals_and_escapes() {
        assert_eq!(scan_char(r#"$""#).unwrap(), (2, '"'));
        assert_eq!(scan_char(r#"$; "#).unwrap(), (2, ';'));
        assert_eq!(scan_char(r#"$\s"#).unwrap(), (3, ' '));
        assert_eq!(scan_char(r#"$\t"#).unwrap(), (3, '\t'));
        assert_eq!(scan_char(r#"$\\"#).unwrap(), (3, '\\'));
        assert_eq!(scan_char(r#"$\101"#).unwrap(), (5, 'A'));
        assert_eq!(scan_char(r#"$\x41"#).unwrap(), (5, 'A'));
        assert_eq!(scan_char(r#"$\x{1F600}"#).unwrap(), (10, '😀'));
        assert_eq!(scan_char(r#"$\^A"#).unwrap(), (4, '\x01'));
    }
}
