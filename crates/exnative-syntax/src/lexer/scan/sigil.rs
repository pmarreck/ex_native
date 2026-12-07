//! Sigils: `~` and a name (one lowercase letter, or uppercase letters and
//! digits), contents between delimiters, and letter modifiers. The contents
//! stay as written: an escaped closing delimiter loses its backslash and every
//! other escape is kept. Lowercase sigils interpolate; delimiters do not nest.

use super::{Scanner, unsupported};
use crate::lexer::{Kind, Part};
use crate::parse::ParseError;

impl Scanner<'_> {
    pub(super) fn sigil(&mut self, line: usize, column: usize) -> Result<Kind, ParseError> {
        self.advance();
        let mut name = String::new();
        match self.peek(0) {
            Some(c) if c.is_ascii_lowercase() => {
                name.push(c);
                self.advance();
            }
            Some(c) if c.is_ascii_uppercase() => {
                while let Some(c) = self
                    .peek(0)
                    .filter(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                {
                    name.push(c);
                    self.advance();
                }
            }
            _ => return unsupported("sigil name", line, column),
        }
        let interpolate = name.starts_with(|c: char| c.is_ascii_lowercase());
        if self.starts_with("\"\"\"") || self.starts_with("'''") {
            let quote = self.peek(0).unwrap();
            let (text, parts, indent) =
                self.heredoc_body(quote, true, interpolate, line, column)?;
            let parts = contents(text, parts, line, column)?;
            let modifiers = self.modifiers();
            let delimiter = quote.to_string().repeat(3);
            return Ok(Kind::Sigil {
                name,
                delimiter,
                parts,
                modifiers,
                indentation: Some(indent),
            });
        }
        let open = self.advance();
        let close = match open {
            Some('(') => ')',
            Some('[') => ']',
            Some('{') => '}',
            Some('<') => '>',
            Some(c @ ('/' | '|' | '"' | '\'')) => c,
            _ => return unsupported("sigil delimiter", line, column),
        };
        let mut text = String::new();
        let mut parts = Vec::new();
        loop {
            match self.peek(0) {
                None => return unsupported("unterminated sigil", line, column),
                Some(c) if c == close => {
                    self.advance();
                    break;
                }
                Some('\\') => {
                    self.advance();
                    match self.advance() {
                        Some(c) if c == close => text.push(c),
                        Some(c) => {
                            text.push('\\');
                            text.push(c);
                        }
                        None => return unsupported("unterminated sigil", line, column),
                    }
                }
                Some('#') if interpolate && self.peek(1) == Some('{') => {
                    if !text.is_empty() {
                        parts.push(Part::Text(std::mem::take(&mut text)));
                    }
                    parts.push(self.interpolation(line, column)?);
                }
                Some(c) => {
                    self.advance();
                    text.push(c);
                }
            }
        }
        let parts = contents(text, parts, line, column)?;
        let modifiers = self.modifiers();
        let delimiter = open.unwrap().to_string();
        Ok(Kind::Sigil {
            name,
            delimiter,
            parts,
            modifiers,
            indentation: None,
        })
    }

    fn modifiers(&mut self) -> String {
        let mut modifiers = String::new();
        while let Some(c) = self.peek(0).filter(char::is_ascii_alphanumeric) {
            modifiers.push(c);
            self.advance();
        }
        modifiers
    }
}

/// The parts inside the sigil's `<<>>`: always at least the text.
fn contents(
    text: String,
    mut parts: Vec<Part>,
    line: usize,
    column: usize,
) -> Result<Vec<Part>, ParseError> {
    if parts.is_empty() {
        if text.is_empty() {
            return unsupported("empty sigil", line, column);
        }
        return Ok(vec![Part::Text(text)]);
    }
    if !text.is_empty() {
        parts.push(Part::Text(text));
    }
    Ok(parts)
}
