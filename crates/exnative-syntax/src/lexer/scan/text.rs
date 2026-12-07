//! Double-quoted strings, heredocs and character literals (`?a`), with the
//! escapes Elixir's documentation lists, and interpolation (`#{...}`). Byte
//! escapes (`\x`) are not written yet; an interpolation in a heredoc must
//! close on its own line.

use super::{Scanner, unsupported};
use crate::lexer::{Kind, Part, push};
use crate::parse::ParseError;

impl Scanner<'_> {
    pub(super) fn string(&mut self, line: usize, column: usize) -> Result<Kind, ParseError> {
        if self.starts_with("\"\"\"") {
            return self.heredoc(line, column);
        }
        self.advance();
        let mut text = String::new();
        let mut parts = Vec::new();
        // Segments are cut from the source before escapes are applied, so a
        // segment of only a backslash-newline still is a part, `""`.
        let mut pending = false;
        loop {
            match self.peek(0) {
                None => return unsupported("unterminated string", line, column),
                Some('"') => {
                    self.advance();
                    break;
                }
                Some('#') if self.peek(1) == Some('{') => {
                    if pending {
                        parts.push(Part::Text(std::mem::take(&mut text)));
                    }
                    pending = false;
                    parts.push(self.interpolation(line, column)?);
                }
                Some('\\') => {
                    self.advance();
                    pending = true;
                    if let Some(c) = self.escape(line, column)? {
                        text.push(c);
                    }
                }
                Some(_) => {
                    pending = true;
                    self.text_cluster(&mut text);
                }
            }
        }
        if pending && !parts.is_empty() {
            parts.push(Part::Text(std::mem::take(&mut text)));
        }
        // `"key": value`; a `:` without whitespace after it starts `::`.
        if self.peek(0) == Some(':') && self.peek(1) != Some(':') {
            if !self.keyword_colon() {
                return unsupported("quoted keyword key", line, column);
            }
            if !parts.is_empty() {
                return Ok(Kind::InterpolatedKey(parts));
            }
            return Ok(Kind::KeywordKey(text));
        }
        Ok(finish(text, parts, None))
    }

    /// The tokens of the `#{...}` at the current position, up to its `}`.
    pub(super) fn interpolation(&mut self, line: usize, column: usize) -> Result<Part, ParseError> {
        let (code_line, code_column) = (self.line, self.column);
        self.advance();
        self.advance();
        let mut tokens = Vec::new();
        let mut depth = 0usize;
        loop {
            let token = self.next_token()?;
            if std::mem::take(&mut self.comment) {
                crate::lexer::after_comment(&mut tokens);
            }
            match token.kind {
                Kind::Eof => return unsupported("unterminated interpolation", line, column),
                Kind::OpenBrace => depth += 1,
                Kind::CloseBrace if depth == 0 => {
                    let (close_line, close_column) = (token.line, token.column);
                    tokens.push(crate::lexer::Token {
                        kind: Kind::Eof,
                        ..token
                    });
                    return Ok(Part::Code {
                        line: code_line,
                        column: code_column,
                        close_line,
                        close_column,
                        tokens,
                    });
                }
                Kind::CloseBrace => depth -= 1,
                _ => {}
            }
            push(&mut tokens, token);
        }
    }

    /// The character an escape after `\` denotes.
    /// The character an escape denotes, or `None` for a backslash-newline,
    /// which joins the lines.
    fn escape(&mut self, line: usize, column: usize) -> Result<Option<char>, ParseError> {
        let mut index = self.position;
        let c = escape_at(&self.chars, &mut index);
        for _ in self.position..index {
            self.advance();
        }
        c.map_or_else(|| unsupported("string escape", line, column), Ok)
    }

    /// A `"""` heredoc: lines after the opening delimiter's line up to the
    /// closing delimiter, each losing the closing delimiter's indentation.
    fn heredoc(&mut self, line: usize, column: usize) -> Result<Kind, ParseError> {
        let (text, parts, indentation) = self.heredoc_body('"', false, true, line, column)?;
        Ok(finish(text, parts, Some(indentation)))
    }

    /// The text and parts of a heredoc opened by three `quote` characters,
    /// and the closing delimiter's indentation. With `raw_escapes`, escapes stay as
    /// written (sigils); with `interpolate`, `#{...}` becomes a code part.
    pub(super) fn heredoc_body(
        &mut self,
        quote: char,
        raw_escapes: bool,
        interpolate: bool,
        line: usize,
        column: usize,
    ) -> Result<(String, Vec<Part>, usize), ParseError> {
        for _ in 0..3 {
            self.advance();
        }
        while matches!(self.peek(0), Some(' ' | '\t')) {
            self.advance();
        }
        if self.peek(0) == Some('\r') && self.peek(1) == Some('\n') {
            self.advance();
        }
        if self.advance() != Some('\n') {
            return unsupported("text after an opening heredoc delimiter", line, column);
        }
        let mut lines: Vec<(Vec<char>, usize)> = Vec::new();
        let indent = loop {
            // The closing delimiter's indentation: spaces and tabs, one each.
            let mut spaces = 0;
            while matches!(self.peek(spaces), Some(' ' | '\t')) {
                spaces += 1;
            }
            if (0..3).all(|offset| self.peek(spaces + offset) == Some(quote)) {
                for _ in 0..spaces + 3 {
                    self.advance();
                }
                break spaces;
            }
            let mut raw = Vec::new();
            let raw_line = self.line;
            while let Some(c) = self.peek(0).filter(|&c| c != '\n') {
                raw.push(c);
                self.advance();
            }
            if self.advance().is_none() {
                return unsupported("unterminated heredoc", line, column);
            }
            lines.push((raw, raw_line));
        };
        let mut text = String::new();
        let mut parts = Vec::new();
        // As in strings, segments are cut before escapes apply; the first
        // always counts, since Elixir reads the body after a newline.
        let mut pending = true;
        for (raw, raw_line) in &lines {
            // Each line loses up to the closing indentation in spaces or tabs.
            let spaces = raw.iter().take_while(|&&c| c == ' ' || c == '\t').count();
            let content = &raw[spaces.min(indent)..];
            let mut joined = false;
            let mut index = 0;
            while index < content.len() {
                let c = content[index];
                index += 1;
                match c {
                    '#' if interpolate && content.get(index) == Some(&'{') => {
                        if pending {
                            parts.push(Part::Text(std::mem::take(&mut text)));
                        }
                        pending = false;
                        let start = index - 1;
                        let mut inner = Scanner::at(
                            content[start..].to_vec(),
                            *raw_line,
                            1 + spaces.min(indent)
                                + crate::lexer::grapheme::count(&content[..start]),
                        );
                        let part = inner.interpolation(line, column).map_err(|_| {
                            crate::parse::ParseError::Unsupported(format!(
                                "interpolation across heredoc lines at {line}:{column}"
                            ))
                        })?;
                        parts.push(part);
                        index = start + inner.position;
                        self.graphemes |= inner.graphemes;
                        continue;
                    }
                    // An escaped closing delimiter loses its backslash even
                    // where other escapes stay as written.
                    '\\' if raw_escapes && content[index..].starts_with(&[quote, quote, quote]) => {
                        text.extend([quote, quote, quote]);
                        index += 3;
                    }
                    '\\' if raw_escapes => {
                        text.push('\\');
                        if let Some(&next) = content.get(index) {
                            text.push(next);
                            index += 1;
                        }
                    }
                    // A backslash ending the line (before LF or CRLF) joins the
                    // next line, which is still trimmed.
                    '\\' if index == content.len() || (content[index..] == ['\r']) => {
                        joined = true;
                        index = content.len();
                    }
                    '\\' => match escape_at(content, &mut index) {
                        Some(Some(c)) => text.push(c),
                        Some(None) => {}
                        None => return unsupported("string escape", line, column),
                    },
                    c => text.push(c),
                }
                pending = true;
            }
            pending = true;
            if !joined {
                text.push('\n');
            }
        }
        if pending && !parts.is_empty() {
            parts.push(Part::Text(std::mem::take(&mut text)));
        }
        Ok((text, parts, indent))
    }

    /// A character literal after `?`: the codepoint, or an escape's.
    pub(super) fn character(&mut self, line: usize, column: usize) -> Result<Kind, ParseError> {
        self.advance();
        let c = match self.advance() {
            Some('\\') => match self.escape(line, column)? {
                Some(c) => c,
                None => return unsupported("character literal", line, column),
            },
            Some(c) if !c.is_whitespace() => c,
            _ => return unsupported("character literal", line, column),
        };
        Ok(Kind::Integer(i64::from(u32::from(c)).into()))
    }
}

/// The character the escape at `index` (just after `\`) denotes, advancing
/// `index` past it: `Some(None)` for a backslash-newline, which joins the
/// lines, and `None` for an escape not written yet.
fn escape_at(chars: &[char], index: &mut usize) -> Option<Option<char>> {
    let c = *chars.get(*index)?;
    *index += 1;
    Some(Some(match c {
        '\n' => return Some(None),
        '\r' if chars.get(*index) == Some(&'\n') => {
            *index += 1;
            return Some(None);
        }
        // `\xHH` is a byte; above 0x7F it is not a character of a string here.
        'x' => {
            let digits: String = chars.get(*index..*index + 2)?.iter().collect();
            let byte = u8::from_str_radix(&digits, 16)
                .ok()
                .filter(|byte| *byte < 0x80)?;
            *index += 2;
            char::from(byte)
        }
        'n' => '\n',
        't' => '\t',
        'r' => '\r',
        's' => ' ',
        'e' => '\u{1b}',
        'a' => '\u{7}',
        'b' => '\u{8}',
        'f' => '\u{c}',
        'v' => '\u{b}',
        'd' => '\u{7f}',
        '0' => '\0',
        'u' => {
            let mut hex = String::new();
            if chars.get(*index) == Some(&'{') {
                *index += 1;
                while let Some(&digit) = chars.get(*index).filter(|digit| digit.is_ascii_hexdigit())
                {
                    hex.push(digit);
                    *index += 1;
                }
                if chars.get(*index) != Some(&'}') || hex.is_empty() || hex.len() > 6 {
                    return None;
                }
                *index += 1;
            } else {
                for _ in 0..4 {
                    let digit = *chars
                        .get(*index)
                        .filter(|digit| digit.is_ascii_hexdigit())?;
                    hex.push(digit);
                    *index += 1;
                }
            }
            char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?
        }
        // Any other escaped character stands for itself.
        c => c,
    }))
}

/// A plain string, or an interpolated one ending with any remaining text;
/// `heredoc` holds a heredoc's indentation.
fn finish(text: String, mut parts: Vec<Part>, heredoc: Option<usize>) -> Kind {
    if parts.is_empty() {
        return Kind::String(text);
    }
    if !text.is_empty() {
        parts.push(Part::Text(text));
    }
    Kind::Interpolated { parts, heredoc }
}
