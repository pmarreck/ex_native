//! Double-quoted strings, single-quoted charlists, their heredocs and
//! character literals (`?a`), with the escapes Elixir's documentation lists,
//! and interpolation (`#{...}`). Text is bytes, where a `\xHH` escape is one
//! byte, which above 0x7F is not a character; a charlist holds the code points
//! of its bytes read as UTF-8, which they must be.

use super::{Opened, Scanner, error_with, syntax, unsupported};
use crate::lexer::messages;
use crate::lexer::{Kind, Part, push};
use crate::parse::ParseError;

/// What quoted text starts, which decides how it may go on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Quoting {
    /// An expression: `"""` opens a heredoc, and text before a `:` and
    /// whitespace is a keyword key.
    Expression,
    /// A function name after `.`: `"""` is `""` and a quote that opens the
    /// next text, interpolation is an error at the opening quote, and the
    /// text is never a keyword key (`x."k": 1` is an error at the `:`).
    Name,
    /// An atom after `:`: `"""` is `""` and a quote that opens the next
    /// text.
    Atom,
}

impl Scanner<'_> {
    /// A double-quoted string, or a heredoc where `quoting` allows one.
    pub(super) fn string(
        &mut self,
        quoting: Quoting,
        line: usize,
        column: usize,
    ) -> Result<Kind, ParseError> {
        self.quoted('"', quoting, line, column)
    }

    /// A charlist, or a heredoc where `quoting` allows one.
    pub(super) fn charlist(
        &mut self,
        quoting: Quoting,
        line: usize,
        column: usize,
    ) -> Result<Kind, ParseError> {
        self.quoted('\'', quoting, line, column)
    }

    /// Text between `quote` characters, or a heredoc of three in an
    /// expression.
    fn quoted(
        &mut self,
        quote: char,
        quoting: Quoting,
        line: usize,
        column: usize,
    ) -> Result<Kind, ParseError> {
        if quoting == Quoting::Expression && (0..3).all(|offset| self.peek(offset) == Some(quote)) {
            return self.heredoc(quote, line, column);
        }
        let what = match quoting {
            Quoting::Expression => "string",
            Quoting::Atom => "atom",
            Quoting::Name => "function name",
        };
        let quote_column = if quoting == Quoting::Atom {
            column + 1
        } else {
            column
        };
        let opened = Opened::new(quote, quote, what, line, quote_column);
        self.advance();
        let mut text = Text::default();
        let mut parts = Vec::new();
        // Segments are cut from the source before escapes are applied, so a
        // segment of only a backslash-newline still is a part, `""`.
        let mut pending = false;
        // Elixir unescapes text only once the whole string is read, so an
        // invalid escape is reported after the string ends, and after any
        // error before that (no closing quote, or one in an interpolation).
        // The first invalid escape, which Elixir reports once the string is
        // read.
        let mut invalid_escape: Option<EscapeError> = None;
        loop {
            match self.peek(0) {
                // Reported at the opening quote, which in an atom follows the
                // `:` this scanner was given.
                None => {
                    return opened.unterminated(self.line, self.column);
                }
                Some(c) if c == quote => {
                    self.advance();
                    break;
                }
                Some('#') if self.peek(1) == Some('{') => {
                    if pending {
                        parts.push(Part::Text(text.take()));
                    }
                    pending = false;
                    parts.push(self.interpolation(&opened)?);
                }
                Some('\\') => {
                    self.advance();
                    pending = true;
                    match self.string_escape() {
                        Ok(escaped) => text.push_escaped(escaped),
                        Err(error) => {
                            invalid_escape.get_or_insert(error);
                        }
                    }
                }
                Some(_) => {
                    pending = true;
                    let mut cluster = String::new();
                    self.text_cluster(&mut cluster);
                    cluster.chars().for_each(|c| text.push_char(c));
                }
            }
        }
        if pending && !parts.is_empty() {
            parts.push(Part::Text(text.take()));
        }
        if quoting == Quoting::Name && !parts.is_empty() {
            return error_with(
                crate::lexer::messages::INTERPOLATION_IN_CALL,
                &quote.to_string(),
                line,
                column,
            );
        }
        // Elixir places an invalid escape at the column its handler holds:
        // after the opening quote for text, at the `:` of a quoted atom, at
        // the quote of a function name.
        if let Some(error) = invalid_escape {
            let at = if quoting == Quoting::Expression {
                column + 1
            } else {
                column
            };
            return error.report(line, at);
        }
        // `"key": value` needs whitespace after the `:`; otherwise the
        // string ends there and the `:` starts the next token, as in
        // `x."q":c`, a call of `q` with the atom `:c`. A quoted atom is
        // never a key: `:"a": 1` is the atom, then a `:` Elixir rejects.
        if quoting == Quoting::Expression
            && self.peek(0) == Some(':')
            && self.peek(1) != Some(':')
            && self.keyword_colon()
        {
            if !parts.is_empty() {
                return Ok(Kind::InterpolatedKey(parts, quote));
            }
            let Ok(key) = String::from_utf8(text.take()) else {
                return unsupported("keyword key that is not UTF-8", line, column);
            };
            return Ok(Kind::KeywordKey(key));
        }
        finish(quote, text, parts, None, line, column)
    }

    /// The tokens of the `#{...}` at the current position, up to its `}`.
    pub(super) fn interpolation(&mut self, opened: &Opened) -> Result<Part, ParseError> {
        let (code_line, code_column) = (self.line, self.column);
        self.advance();
        self.advance();
        let mut tokens = Vec::new();
        // Elixir tokenizes the code with no openers, and the first `}`
        // closing nothing ends it; other delimiter errors stand.
        let mut delimiters = crate::lexer::Delimiters::default();
        loop {
            let token = self.next_token()?;
            if std::mem::take(&mut self.comment) {
                crate::lexer::after_comment(&mut tokens);
            }
            match token.kind {
                Kind::Eof => return opened.unterminated_interpolation(token.line, token.column),
                Kind::CloseBrace if delimiters.is_empty() => {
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
                _ => delimiters.check(&token, tokens.last(), self.indentation)?,
            }
            push(&mut tokens, token)?;
        }
    }

    /// The escape at the current position (after `\`) in a string, or why
    /// it is invalid. As Elixir reads a string before it unescapes it, an
    /// invalid escape consumes only the character after the backslash, and
    /// the text goes on from there.
    fn string_escape(&mut self) -> Result<Escaped, EscapeError> {
        let mut index = self.position;
        match escape_at(&self.chars, &mut index) {
            Ok(escaped) => {
                for _ in self.position..index {
                    self.advance();
                }
                Ok(escaped)
            }
            Err(error) => {
                self.advance();
                Err(error)
            }
        }
    }

    /// What the escape at the current position (after `\`) denotes.
    fn escape(&mut self, line: usize, column: usize) -> Result<Escaped, ParseError> {
        let mut index = self.position;
        let c = escape_at(&self.chars, &mut index);
        for _ in self.position..index {
            self.advance();
        }
        c.or_else(|_| unsupported("string escape", line, column))
    }

    /// A `"""` or `'''` heredoc: lines after the opening delimiter's line up
    /// to the closing delimiter, each losing the closing delimiter's
    /// indentation.
    fn heredoc(&mut self, quote: char, line: usize, column: usize) -> Result<Kind, ParseError> {
        let (text, parts, indentation) = self.heredoc_body(quote, false, true, line, column)?;
        finish(quote, text, parts, Some(indentation), line, column)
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
    ) -> Result<(Text, Vec<Part>, usize), ParseError> {
        for _ in 0..3 {
            self.advance();
        }
        while matches!(self.peek(0), Some(' ' | '\t')) {
            self.advance();
        }
        if self.peek(0) == Some('\r') && self.peek(1) == Some('\n') {
            self.advance();
        }
        // Elixir places text after the opening delimiter just past it.
        if self.advance() != Some('\n') {
            return error_with(
                crate::lexer::messages::HEREDOC_HEADER,
                &quote.to_string().repeat(3),
                line,
                column + 3,
            );
        }
        let (pieces, indent) = self.heredoc_pieces(quote, interpolate, line, column)?;
        let mut text = Text::default();
        let mut parts = Vec::new();
        // As in strings, segments are cut before escapes apply; the first
        // always counts, since Elixir reads the body after a newline.
        let mut pending = true;
        for piece in pieces {
            let (raw, starts_line, ends_line) = match piece {
                Piece::Code(part) => {
                    if pending {
                        parts.push(Part::Text(text.take()));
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
                        (0..3).for_each(|_| text.push_char(quote));
                        index += 3;
                    }
                    '\\' if raw_escapes => {
                        text.push_char('\\');
                        if let Some(&next) = content.get(index) {
                            text.push_char(next);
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
                        Ok(escaped) => text.push_escaped(escaped),
                        Err(error) => return error.report(line, column),
                    },
                    c => text.push_char(c),
                }
                pending = true;
            }
            if ends_line {
                pending = true;
                if !joined {
                    text.push_char('\n');
                }
            }
        }
        if pending && !parts.is_empty() {
            parts.push(Part::Text(text.take()));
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
                    None => {
                        return Opened::heredoc(quote, line, column)
                            .unterminated(self.line, self.column);
                    }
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
                pieces.push(Piece::Code(
                    self.interpolation(&Opened::heredoc(quote, line, column))?,
                ));
            }
            starts_line = ends_line;
        }
    }

    /// A character literal after `?`: the codepoint, or an escape's; any
    /// character may follow `?`, a line break included, and `?\` before a
    /// line break is that line break.
    pub(super) fn character(&mut self, line: usize, column: usize) -> Result<Kind, ParseError> {
        self.advance();
        let code = match self.advance() {
            Some('\\') => match self.escape(line, column)? {
                Escaped::Char(c) => u32::from(c),
                Escaped::Byte(byte) => u32::from(byte),
                Escaped::Join => u32::from('\n'),
            },
            Some(c) => u32::from(c),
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

/// Text as bytes: characters as UTF-8, and `\xHH` escapes as bytes.
#[derive(Default)]
pub(super) struct Text {
    bytes: Vec<u8>,
}

impl Text {
    fn push_char(&mut self, c: char) {
        self.bytes
            .extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
    }

    fn push_escaped(&mut self, escaped: Escaped) {
        match escaped {
            Escaped::Char(c) => self.push_char(c),
            Escaped::Byte(byte) => self.bytes.push(byte),
            Escaped::Join => {}
        }
    }

    /// The bytes so far, leaving the text empty.
    fn take(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.bytes)
    }

    pub(super) fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

/// Why an escape is invalid, as Elixir's `unescape_chars/3` tells.
#[derive(Debug)]
pub(super) enum EscapeError {
    /// A backslash at the end of the input.
    End,
    /// `\x` without two hexadecimal digits.
    Hex,
    /// `\u` without four digits or one to six in braces.
    Unicode,
    /// `\u` digits, as written, that name no character.
    CodePoint(String),
}

impl EscapeError {
    /// Elixir's error: its message, ". Syntax error after: " and `\x` or
    /// `\u`.
    pub(super) fn report<T>(&self, line: usize, column: usize) -> Result<T, ParseError> {
        let (message, token) = match self {
            EscapeError::End => return syntax("a backslash at the end of the input", line, column),
            EscapeError::Hex => (messages::HEX_ESCAPE.to_owned(), "\\x"),
            EscapeError::Unicode => (messages::UNICODE_ESCAPE.to_owned(), "\\u"),
            EscapeError::CodePoint(digits) => (messages::code_point(digits), "\\u"),
        };
        error_with(
            &format!("{message}{}", messages::SYNTAX_ERROR_AFTER),
            token,
            line,
            column,
        )
    }
}

/// What the escape at `index` (just after `\`) denotes, advancing `index`
/// past it, or why it is invalid.
fn escape_at(chars: &[char], index: &mut usize) -> Result<Escaped, EscapeError> {
    let c = *chars.get(*index).ok_or(EscapeError::End)?;
    *index += 1;
    Ok(Escaped::Char(match c {
        '\n' => return Ok(Escaped::Join),
        '\r' if chars.get(*index) == Some(&'\n') => {
            *index += 1;
            return Ok(Escaped::Join);
        }
        'x' => {
            let digits: String = chars
                .get(*index..*index + 2)
                .ok_or(EscapeError::Hex)?
                .iter()
                .collect();
            if !digits.chars().all(|d| d.is_ascii_hexdigit()) {
                return Err(EscapeError::Hex);
            }
            let byte = u8::from_str_radix(&digits, 16).map_err(|_| EscapeError::Hex)?;
            *index += 2;
            return Ok(Escaped::Byte(byte));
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
                    return Err(EscapeError::Unicode);
                }
                *index += 1;
            } else {
                for _ in 0..4 {
                    let digit = *chars
                        .get(*index)
                        .filter(|digit| digit.is_ascii_hexdigit())
                        .ok_or(EscapeError::Unicode)?;
                    hex.push(digit);
                    *index += 1;
                }
            }
            u32::from_str_radix(&hex, 16)
                .ok()
                .and_then(char::from_u32)
                .ok_or(EscapeError::CodePoint(hex))?
        }
        // Any other escaped character stands for itself.
        c => c,
    }))
}

/// A plain string or charlist, or an interpolated one ending with any
/// remaining text; `heredoc` holds a heredoc's indentation. A plain
/// charlist's bytes must be UTF-8, as Elixir requires.
fn finish(
    quote: char,
    mut text: Text,
    mut parts: Vec<Part>,
    heredoc: Option<usize>,
    line: usize,
    column: usize,
) -> Result<Kind, ParseError> {
    let literal = parts.is_empty();
    if !literal && !text.bytes.is_empty() {
        parts.push(Part::Text(text.take()));
    }
    Ok(match (quote, literal) {
        ('\'', true) => {
            let Ok(chars) = String::from_utf8(text.bytes) else {
                return syntax("a charlist that is not UTF-8", line, column);
            };
            Kind::Charlist {
                codes: chars.chars().map(u32::from).collect(),
                parts,
                heredoc,
            }
        }
        ('\'', false) => Kind::Charlist {
            codes: Vec::new(),
            parts,
            heredoc,
        },
        (_, true) => Kind::String(text.bytes),
        (_, false) => Kind::Interpolated { parts, heredoc },
    })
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
