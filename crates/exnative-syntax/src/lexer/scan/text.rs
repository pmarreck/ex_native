//! Double-quoted strings, heredocs and character literals (`?a`), with the
//! escapes Elixir's documentation lists, and interpolation (`#{...}`). String
//! text is bytes: a `\xHH` escape is one byte, which above 0x7F is not a
//! character.

use super::{Scanner, unsupported};
use crate::lexer::{Kind, Part, push};
use crate::parse::ParseError;

impl Scanner<'_> {
    pub(super) fn string(&mut self, line: usize, column: usize) -> Result<Kind, ParseError> {
        if self.starts_with("\"\"\"") {
            return self.heredoc(line, column);
        }
        self.advance();
        let mut text = Vec::new();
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
                    push_escaped(&mut text, self.escape(line, column)?);
                }
                Some(_) => {
                    pending = true;
                    let mut cluster = String::new();
                    self.text_cluster(&mut cluster);
                    text.extend_from_slice(cluster.as_bytes());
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
            let Ok(key) = String::from_utf8(text) else {
                return unsupported("keyword key that is not UTF-8", line, column);
            };
            return Ok(Kind::KeywordKey(key));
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

    /// What the escape at the current position (after `\`) denotes.
    fn escape(&mut self, line: usize, column: usize) -> Result<Escaped, ParseError> {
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
    ) -> Result<(Vec<u8>, Vec<Part>, usize), ParseError> {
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
        let (pieces, indent) = self.heredoc_pieces(quote, interpolate, line, column)?;
        let mut text = Vec::new();
        let mut parts = Vec::new();
        // As in strings, segments are cut before escapes apply; the first
        // always counts, since Elixir reads the body after a newline.
        let mut pending = true;
        for piece in pieces {
            let (raw, starts_line, ends_line) = match piece {
                Piece::Code(part) => {
                    if pending {
                        parts.push(Part::Text(std::mem::take(&mut text)));
                    }
                    pending = false;
                    parts.push(part);
                    continue;
                }
                Piece::Text {
                    raw,
                    starts_line,
                    ends_line,
                } => (raw, starts_line, ends_line),
            };
            // A line loses up to the closing indentation in spaces or tabs;
            // text after an interpolation's `}` is not at a line's start.
            let spaces = raw.iter().take_while(|&&c| c == ' ' || c == '\t').count();
            let content = if starts_line {
                &raw[spaces.min(indent)..]
            } else {
                &raw[..]
            };
            let mut joined = false;
            let mut index = 0;
            while index < content.len() {
                let c = content[index];
                index += 1;
                match c {
                    // An escaped closing delimiter loses its backslash even
                    // where other escapes stay as written.
                    '\\' if raw_escapes && content[index..].starts_with(&[quote, quote, quote]) => {
                        (0..3).for_each(|_| push_char(&mut text, quote));
                        index += 3;
                    }
                    '\\' if raw_escapes => {
                        text.push(b'\\');
                        if let Some(&next) = content.get(index) {
                            push_char(&mut text, next);
                            index += 1;
                        }
                    }
                    // A backslash ending the line (before LF or CRLF) joins the
                    // next line, which is still trimmed.
                    '\\' if ends_line && (index == content.len() || content[index..] == ['\r']) => {
                        joined = true;
                        index = content.len();
                    }
                    '\\' => match escape_at(content, &mut index) {
                        Some(escaped) => push_escaped(&mut text, escaped),
                        None => return unsupported("string escape", line, column),
                    },
                    c => push_char(&mut text, c),
                }
                pending = true;
            }
            if ends_line {
                pending = true;
                if !joined {
                    text.push(b'\n');
                }
            }
        }
        if pending && !parts.is_empty() {
            parts.push(Part::Text(std::mem::take(&mut text)));
        }
        Ok((text, parts, indent))
    }

    /// A heredoc's body up to its closing delimiter, as pieces of text and
    /// interpolations, and the closing delimiter's indentation. Code inside an
    /// interpolation is scanned in place, so it may span lines and hold
    /// heredocs of its own; the delimiter closes only at the start of a line.
    fn heredoc_pieces(
        &mut self,
        quote: char,
        interpolate: bool,
        line: usize,
        column: usize,
    ) -> Result<(Vec<Piece>, usize), ParseError> {
        let mut pieces = Vec::new();
        let mut starts_line = true;
        loop {
            if starts_line {
                // The closing delimiter's indentation: spaces and tabs, one each.
                let mut spaces = 0;
                while matches!(self.peek(spaces), Some(' ' | '\t')) {
                    spaces += 1;
                }
                if (0..3).all(|offset| self.peek(spaces + offset) == Some(quote)) {
                    for _ in 0..spaces + 3 {
                        self.advance();
                    }
                    return Ok((pieces, spaces));
                }
            }
            let mut raw = String::new();
            let ends_line = loop {
                match self.peek(0) {
                    None => return unsupported("unterminated heredoc", line, column),
                    Some('\n') => {
                        self.advance();
                        break true;
                    }
                    Some('#') if interpolate && self.peek(1) == Some('{') => break false,
                    // An escaped character is kept with its backslash (so `\#{`
                    // starts no interpolation), except a line break, which
                    // ends the line as any other.
                    Some('\\') if !matches!(self.peek(1), None | Some('\n' | '\r')) => {
                        raw.extend(self.advance());
                        self.text_cluster(&mut raw);
                    }
                    Some(_) => self.text_cluster(&mut raw),
                }
            };
            pieces.push(Piece::Text {
                raw: raw.chars().collect(),
                starts_line,
                ends_line,
            });
            if !ends_line {
                pieces.push(Piece::Code(self.interpolation(line, column)?));
            }
            starts_line = ends_line;
        }
    }

    /// A character literal after `?`: the codepoint, or an escape's.
    pub(super) fn character(&mut self, line: usize, column: usize) -> Result<Kind, ParseError> {
        self.advance();
        let code = match self.advance() {
            Some('\\') => match self.escape(line, column)? {
                Escaped::Char(c) => u32::from(c),
                Escaped::Byte(byte) => u32::from(byte),
                Escaped::Join => return unsupported("character literal", line, column),
            },
            Some(c) if !c.is_whitespace() => u32::from(c),
            _ => return unsupported("character literal", line, column),
        };
        Ok(Kind::Integer(i64::from(code).into()))
    }
}

/// What an escape denotes.
enum Escaped {
    Char(char),
    /// `\xHH`: one byte, which above 0x7F is not a character.
    Byte(u8),
    /// A backslash before a line break, which joins the lines.
    Join,
}

fn push_char(text: &mut Vec<u8>, c: char) {
    text.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
}

fn push_escaped(text: &mut Vec<u8>, escaped: Escaped) {
    match escaped {
        Escaped::Char(c) => push_char(text, c),
        Escaped::Byte(byte) => text.push(byte),
        Escaped::Join => {}
    }
}

/// What the escape at `index` (just after `\`) denotes, advancing `index`
/// past it, or `None` for an escape not written yet.
fn escape_at(chars: &[char], index: &mut usize) -> Option<Escaped> {
    let c = *chars.get(*index)?;
    *index += 1;
    Some(Escaped::Char(match c {
        '\n' => return Some(Escaped::Join),
        '\r' if chars.get(*index) == Some(&'\n') => {
            *index += 1;
            return Some(Escaped::Join);
        }
        'x' => {
            let digits: String = chars.get(*index..*index + 2)?.iter().collect();
            let byte = u8::from_str_radix(&digits, 16).ok()?;
            *index += 2;
            return Some(Escaped::Byte(byte));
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
fn finish(text: Vec<u8>, mut parts: Vec<Part>, heredoc: Option<usize>) -> Kind {
    if parts.is_empty() {
        return Kind::String(text);
    }
    if !text.is_empty() {
        parts.push(Part::Text(text));
    }
    Kind::Interpolated { parts, heredoc }
}

/// A piece of a heredoc's body: the text of a line, or of the part of one
/// before or after an interpolation, or an interpolation.
enum Piece {
    Text {
        raw: Vec<char>,
        starts_line: bool,
        ends_line: bool,
    },
    Code(Part),
}
