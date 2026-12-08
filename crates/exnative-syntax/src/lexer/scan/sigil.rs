//! Sigils: `~` and a name (one lowercase letter, or uppercase letters and
//! digits), contents between delimiters, and letter modifiers. The contents
//! stay as written: an escaped closing delimiter loses its backslash and every
//! other escape is kept. Lowercase sigils interpolate; delimiters do not nest.

use super::{Scanner, syntax, unsupported};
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
        // A lowercase letter after the name (`~sa`, `~Ab`) makes no valid
        // name, which Elixir reports at the `~`.
        if self.peek(0).is_some_and(|c| c.is_ascii_lowercase()) {
            return syntax("an invalid sigil name", line, column);
        }
        // At the end of the input Elixir drops the incomplete sigil: the
        // tokens end before it.
        if self.peek(0).is_none() {
            return Ok(Kind::Eof);
        }
        let interpolate = name.starts_with(|c: char| c.is_ascii_lowercase());
        // Errors in the contents are placed at the opening delimiter.
        let (open_line, open_column) = (self.line, self.column);
        if self.starts_with("\"\"\"") || self.starts_with("'''") {
            let quote = self.peek(0).unwrap();
            let (text, parts, indent) =
                self.heredoc_body(quote, true, interpolate, open_line, open_column)?;
            let parts = contents(text.into_bytes(), parts);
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
            _ => return syntax("an invalid sigil delimiter", line, column),
        };
        let mut text = String::new();
        let mut parts = Vec::new();
        loop {
            match self.peek(0) {
                None => return syntax("an unterminated sigil", open_line, open_column),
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
                        None => return syntax("an unterminated sigil", open_line, open_column),
                    }
                }
                Some('#') if interpolate && self.peek(1) == Some('{') => {
                    if !text.is_empty() {
                        parts.push(Part::Text(std::mem::take(&mut text).into_bytes()));
                    }
                    parts.push(self.interpolation(open_line, open_column)?);
                }
                Some(_) => self.text_cluster(&mut text),
            }
        }
        let parts = contents(text.into_bytes(), parts);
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
fn contents(text: Vec<u8>, mut parts: Vec<Part>) -> Vec<Part> {
    // Empty contents are one empty segment, as in Elixir.
    if parts.is_empty() {
        return vec![Part::Text(text)];
    }
    if !text.is_empty() {
        parts.push(Part::Text(text));
    }
    parts
}
