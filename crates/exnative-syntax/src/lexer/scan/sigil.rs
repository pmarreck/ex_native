//! Sigils: `~` and a name (one lowercase letter, or uppercase letters and
//! digits), contents between delimiters, and letter modifiers. The contents
//! stay as written: an escaped closing delimiter loses its backslash and every
//! other escape is kept. Lowercase sigils interpolate; delimiters do not nest.

use super::{Opened, Scanner, atom_from_quoted, error_with, syntax, unsupported};
use crate::lexer::{Kind, Part, messages, warnings};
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
        // Elixir's token is `~`, the name and the whole rest of the input.
        if self.peek(0).is_some_and(|c| c.is_ascii_lowercase()) {
            let rest: String = self.chars[self.position..].iter().collect();
            return error_with(
                messages::SIGIL_NAME,
                &format!("~{name}{rest}"),
                line,
                column,
            );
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
            sigil_atom(&name, line, column)?;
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
        // Elixir rejects a delimiter before it reads any text, so a
        // character it forbids in text (a CR before no LF) is no line break
        // in a string here, as passing over it would report.
        let close = match self.peek(0) {
            Some('(') => ')',
            Some('[') => ']',
            Some('{') => '}',
            Some('<') => '>',
            Some(c @ ('/' | '|' | '"' | '\'')) => c,
            Some(c) => {
                // Elixir names the character at its own column and places the
                // error at the `~`.
                let at = column + 1 + name.chars().count();
                return error_with(
                    messages::SIGIL_DELIMITER,
                    &messages::sigil_delimiter(c, at),
                    line,
                    column,
                );
            }
            None => return syntax("an invalid sigil delimiter", line, column),
        };
        let open = self.advance();
        // Elixir names a sigil by `~`, the first letter of its name and
        // its opening delimiter.
        let opened = Opened::new(
            open.unwrap_or(close),
            close,
            format!(
                "sigil ~{}{}",
                name.chars().next().unwrap_or_default(),
                open.unwrap_or(close)
            ),
            open_line,
            open_column,
        );
        let mut text = String::new();
        let mut parts = Vec::new();
        loop {
            match self.peek(0) {
                None => return opened.unterminated(self.line, self.column),
                Some(c) if c == close => {
                    self.advance();
                    break;
                }
                Some('\\') => {
                    let (escape_line, escape_column) = (self.line, self.column);
                    self.advance();
                    match self.peek(0) {
                        Some(c) if c == close => {
                            // Elixir deprecates escaping an uppercase sigil's
                            // closing delimiter, and warns at the backslash.
                            if !interpolate {
                                self.note_warning(
                                    escape_line,
                                    escape_column,
                                    warnings::escaped_uppercase_sigil_close(close),
                                );
                            }
                            self.advance();
                            text.push(c);
                        }
                        // Elixir reads `\#{` as three characters, and after
                        // any other backslash the grapheme cluster that
                        // follows, in one column (elixir_interpolation:extract/8).
                        Some('#') if interpolate && self.peek(1) == Some('{') => {
                            text.push('\\');
                            text.extend(self.advance());
                            text.extend(self.advance());
                        }
                        Some(_) => {
                            text.push('\\');
                            self.text_cluster(&mut text);
                        }
                        None => return opened.unterminated(self.line, self.column),
                    }
                }
                Some('#') if interpolate && self.peek(1) == Some('{') => {
                    if !text.is_empty() {
                        parts.push(Part::Text(std::mem::take(&mut text).into_bytes()));
                    }
                    parts.push(self.interpolation(&opened)?);
                }
                Some(_) => self.text_cluster(&mut text),
            }
        }
        let parts = contents(text.into_bytes(), parts);
        sigil_atom(&name, line, column)?;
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
/// The limit on the atom `sigil_NAME` names (`add_sigil_token/12`), which
/// Elixir checks for a name of more than one letter once the contents are
/// read, before the modifiers, and reports at the `~`.
fn sigil_atom(name: &str, line: usize, column: usize) -> Result<(), ParseError> {
    match name.len() > 1 {
        true => atom_from_quoted(&format!("sigil_{name}"), line, column),
        false => Ok(()),
    }
}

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
