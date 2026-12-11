//! Double-quoted strings, single-quoted charlists, their heredocs and
//! character literals (`?a`), with the escapes Elixir's documentation lists,
//! and interpolation (`#{...}`). Text is bytes, where a `\xHH` escape is one
//! byte, which above 0x7F is not a character; a charlist holds the code points
//! of its bytes read as UTF-8, which they must be.

use super::{Opened, Scanner, atom_from_name, atom_from_quoted, error_with, syntax, unsupported};
use crate::lexer::grapheme::cluster_len;
use crate::lexer::{Delimiters, Kind, Part, Token, after_comment, invalid_do, push};
use crate::lexer::{messages, warnings};
use crate::parse::ParseError;

mod heredoc;
mod swallowed;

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
            if quote == '\'' {
                self.note_warning(line, column, warnings::SINGLE_QUOTED_HEREDOC);
            }
            return self.heredoc(quote, line, column);
        }
        // Elixir warns of single quotes around an atom or a call before it
        // reads the text, and of the rest once it has.
        if quote == '\'' {
            match quoting {
                Quoting::Atom => self.note_warning(line, column, warnings::SINGLE_QUOTED_ATOM),
                Quoting::Name => self.note_warning(line, column, warnings::SINGLE_QUOTED_CALL),
                Quoting::Expression => {}
            }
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
        // The text as written, escapes included, which decides whether the
        // quotes were needed.
        let raw_start = self.position;
        let raw_end;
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
                    raw_end = self.position;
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
                    self.after_backslash(quote, &mut text, &mut invalid_escape);
                }
                Some(_) => {
                    pending = true;
                    let mut cluster = String::new();
                    self.text_cluster(&mut cluster);
                    self.push_text_cluster(&cluster, quote, &mut text, &mut invalid_escape);
                }
            }
        }
        if pending && !parts.is_empty() {
            parts.push(Part::Text(text.take()));
        }
        if quoting == Quoting::Name && !parts.is_empty() {
            return error_with(
                messages::INTERPOLATION_IN_CALL,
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
        // A function name, after its escapes, is an atom with the limit.
        atom_from_name(
            quoting == Quoting::Name && parts.is_empty(),
            &text.bytes,
            line,
            column,
        )?;
        let raw: String = self.chars[raw_start..raw_end].iter().collect();
        let needless = parts.is_empty() && warnings::unquoted_name(&raw);
        match quoting {
            Quoting::Atom if needless => {
                self.note_warning(line, column, warnings::needless_atom_quotes(&raw))
            }
            Quoting::Name if needless => {
                self.note_warning(line, column, warnings::needless_call_quotes(&raw))
            }
            _ => {}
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
            if needless {
                self.note_warning(line, column, warnings::needless_keyword_quotes(&raw));
            } else if quote == '\'' {
                self.note_warning(line, column, warnings::SINGLE_QUOTED_KEYWORD);
            }
            if !parts.is_empty() {
                return Ok(Kind::InterpolatedKey(parts, quote));
            }
            let Ok(key) = String::from_utf8(text.take()) else {
                return unsupported("keyword key that is not UTF-8", line, column);
            };
            return atom_from_quoted(&key, line, column).map(|()| Kind::KeywordKey(key));
        }
        if quoting == Quoting::Expression && quote == '\'' {
            self.note_warning(line, column, warnings::SINGLE_QUOTED_CHARLIST);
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
        let mut delimiters = Delimiters::default();
        loop {
            let token = self.next_token()?;
            if std::mem::take(&mut self.comment) {
                after_comment(&mut tokens);
            }
            // The code is tokenized as any other, `do` checked as it comes.
            if token.kind == Kind::Do {
                invalid_do(&tokens, &token)?;
            }
            match token.kind {
                // A delimiter left open in the code is missing first, else
                // the interpolation, whose end Elixir places at its `#`.
                Kind::Eof => {
                    delimiters.finish(token.line, token.column)?;
                    return opened.unterminated_interpolation(code_line, code_column);
                }
                Kind::CloseBrace if delimiters.is_empty() => {
                    let (close_line, close_column) = (token.line, token.column);
                    tokens.push(Token {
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

    /// The escape after a backslash in a string, which the scanner has
    /// passed, and the characters that extend the grapheme cluster of its
    /// last character.
    fn after_backslash(
        &mut self,
        quote: char,
        text: &mut Text,
        invalid_escape: &mut Option<EscapeError>,
    ) {
        let escaped_char = self.peek(0);
        match self.string_escape() {
            Ok(escaped) => text.push_escaped(escaped),
            Err(error) => {
                invalid_escape.get_or_insert(error);
            }
        }
        // Elixir reads a backslash and the grapheme cluster after it, then
        // the rest as text, and unescapes the string only once it is read
        // (elixir_interpolation:extract/8). So the characters that extend the
        // cluster of an escape's last character take no column of their own,
        // except after an escaped quote, which Elixir reads with its
        // backslash, and `\#{`, whose `{` it reads with them.
        if escaped_char == Some('#') && self.peek(0) == Some('{') {
            text.push_char('{');
            self.advance();
        } else if escaped_char != Some(quote) {
            self.escape_cluster_tail(text);
        }
    }

    /// After an escape, the characters that extend the grapheme cluster of
    /// its last character, which Elixir counts in that character's column.
    fn escape_cluster_tail(&mut self, text: &mut Text) {
        let Some(last) = self.position.checked_sub(1) else {
            return;
        };
        let length = cluster_len(&self.chars[last..]);
        let column = self.column;
        for _ in 1..length {
            match self.peek(0) {
                None | Some('\r' | '\n') => break,
                Some(_) => {
                    if let Some(c) = self.advance() {
                        text.push_char(c);
                    }
                }
            }
        }
        self.column = column;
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

    /// A character literal after `?`, as Elixir's tokenizer reads it: the
    /// character after `?`, any but a carriage return, or after `?\` the one
    /// character after the backslash, mapped as
    /// `elixir_interpolation:unescape_map/1` maps it. There are no `\x` or
    /// `\u` escapes here: `?\x41` is `?x` before `41`. A `?\` that ends the
    /// source is the backslash.
    pub(super) fn character(&mut self, line: usize, column: usize) -> Result<Kind, ParseError> {
        self.advance();
        let code = match (self.peek(0), self.peek(1)) {
            (Some('\\'), Some('\r')) => {
                return error_with(warnings::BARE_CR_AFTER_BACKSLASH, "\\u000D", line, column);
            }
            (Some('\r'), _) => {
                return error_with(warnings::BARE_CR, "\\u000D", line, column);
            }
            (Some('\\'), Some(escaped)) => {
                self.advance();
                self.advance();
                let c = warnings::unescape_map(escaped);
                if c == escaped
                    && escaped != '\\'
                    && let Some(message) = warnings::character_after_backslash(c)
                {
                    self.note_warning(line, column, message);
                }
                c
            }
            (Some(c), _) => {
                self.advance();
                if let Some(message) = warnings::character_after_question_mark(c) {
                    self.note_warning(line, column, message);
                }
                c
            }
            (None, _) => return unsupported("character literal", line, column),
        };
        Ok(Kind::Integer(i64::from(u32::from(code)).into()))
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
