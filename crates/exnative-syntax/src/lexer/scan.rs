//! Character-level scanning into tokens.

mod errors;
mod number;
mod operator;
pub(crate) use operator::DOT_OPERATORS;
pub(crate) use operator::unexpected_token;
mod sigil;
mod text;
use text::Quoting;

use super::word::{self, Word, WordError, WordKind};
use super::{Kind, Token};
use super::{messages, warnings};
use crate::errors::{Message, SyntaxError};
use crate::parse::ParseError;
use crate::warnings::Warning;
use errors::{
    Opened, atom_from_identifier, atom_from_name, atom_from_quoted, error_with, forbidden_error,
    invalid_character, keyword_without_space, syntax, unsupported,
};
use operator::WORD_OPERATORS;

pub struct Scanner<'a> {
    chars: Vec<char>,
    position: usize,
    line: usize,
    column: usize,
    _source: &'a str,
    /// Set when a comment is skipped; the tokenizer clears it.
    pub comment: bool,
    /// Set when a string-like literal holds a Prepend character, whose
    /// cluster Elixir may extend past the closing delimiter.
    pub graphemes: bool,
    /// Whether the last token other than a newline was a `.`, after which
    /// quotes open no heredoc.
    after_dot: bool,
    /// The first character Elixir forbids in strings that the current
    /// top-level token passed over: its index, line and column.
    forbidden_at: Option<(usize, usize, usize)>,
    /// Elixir's indentation: the leading spaces and tabs of the line the
    /// last newline outside any text began (0 before the first).
    pub(crate) indentation: usize,
    /// The warnings Elixir's tokenizer gives, in order.
    pub(crate) warnings: Vec<Warning>,
}

/// Characters Elixir rejects in comments and strings: bidirectional
/// formatting controls, which can disguise code, and line breaks other than
/// LF and CRLF (a CR is allowed only before LF).
fn forbidden(text: &[char], index: usize) -> bool {
    match text[index] {
        '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' => true,
        '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}' => true,
        '\r' => text.get(index + 1) != Some(&'\n'),
        _ => false,
    }
}

fn identifier_start(c: char) -> bool {
    c.is_ascii_lowercase() || c == '_'
}

impl<'a> Scanner<'a> {
    pub fn new(source: &'a str) -> Self {
        Self {
            chars: source.chars().collect(),
            position: 0,
            line: 1,
            column: 1,
            _source: source,
            comment: false,
            graphemes: false,
            after_dot: false,
            forbidden_at: None,
            indentation: 0,
            warnings: Vec::new(),
        }
    }

    /// `prepend_warning/4`: Elixir's tokenizer collects its warnings in order.
    pub(super) fn note_warning(&mut self, line: usize, column: usize, message: impl Into<String>) {
        self.warnings
            .push(Warning::new(line, Some(column), message));
    }

    fn peek(&self, offset: usize) -> Option<char> {
        self.chars.get(self.position + offset).copied()
    }

    fn advance(&mut self) -> Option<char> {
        let c = self.peek(0)?;
        if self.forbidden_at.is_none() && forbidden(&self.chars, self.position) {
            self.forbidden_at = Some((self.position, self.line, self.column));
        }
        self.position += 1;
        if c == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        Some(c)
    }

    /// Appends the grapheme cluster at the current position to `text`; inside
    /// strings Elixir advances the column once per cluster.
    fn text_cluster(&mut self, text: &mut String) {
        let length = crate::lexer::grapheme::cluster_len(&self.chars[self.position..]);
        if length <= 1 || matches!(self.peek(0), Some('\r' | '\n')) {
            text.extend(self.advance());
            return;
        }
        let column = self.column;
        for _ in 0..length {
            text.extend(self.advance());
        }
        self.column = column + 1;
    }

    /// What quoted text at the current position starts: after `.`, even
    /// across newlines, a function name.
    fn quoting(&self) -> Quoting {
        match self.after_dot {
            true => Quoting::Name,
            false => Quoting::Expression,
        }
    }

    fn starts_with(&self, text: &str) -> bool {
        text.chars()
            .enumerate()
            .all(|(index, c)| self.peek(index) == Some(c))
    }

    /// The next token at the top level, outside any interpolation.
    pub fn next_top_token(&mut self) -> Result<Token, ParseError> {
        self.forbidden_at = None;
        self.next_token()
    }

    /// Where the first forbidden character at or after `start` is, if the
    /// current top-level token passed over one.
    fn forbidden_since(&self, start: usize) -> Option<(usize, usize, usize)> {
        self.forbidden_at.filter(|&(index, _, _)| index >= start)
    }

    pub fn next_token(&mut self) -> Result<Token, ParseError> {
        let mut space_before = false;
        let mut comment_column = None;
        let mut crlf_column = None;
        loop {
            match self.peek(0) {
                Some(' ' | '\t') => {
                    self.advance();
                    space_before = true;
                }
                // Elixir does not advance the column through a comment: the
                // newline after one is positioned at its `#`, and so is a
                // forbidden character in it.
                Some('#') => {
                    self.comment = true;
                    let (hash_line, hash_column) = (self.line, self.column);
                    comment_column.get_or_insert(hash_column);
                    while self.peek(0).is_some_and(|c| c != '\n') {
                        if forbidden(&self.chars, self.position) {
                            return forbidden_error(
                                self.chars[self.position],
                                false,
                                hash_line,
                                hash_column,
                            );
                        }
                        self.advance();
                    }
                }
                // A backslash before a newline continues the line: it is
                // whitespace, as long as more source follows.
                Some('\\')
                    if (self.peek(1) == Some('\n') && self.peek(2).is_some())
                        || (self.peek(1) == Some('\r')
                            && self.peek(2) == Some('\n')
                            && self.peek(3).is_some()) =>
                {
                    while self.advance() != Some('\n') {}
                    space_before = true;
                }
                // A CRLF newline is positioned at its CR.
                Some('\r') if self.peek(1) == Some('\n') => {
                    crlf_column = Some(self.column);
                    self.advance();
                }
                _ => break,
            }
        }
        let (line, mut column) = (self.line, self.column);
        let start = self.position;
        // Elixir reads text left to right and stops at a forbidden
        // character, before any later error in the same text (no closing
        // delimiter, an invalid escape).
        let kind = match self.kind(line, column) {
            Ok(kind) => kind,
            Err(error) => match self.forbidden_since(start) {
                Some((at_index, at_line, at_column)) => {
                    return forbidden_error(self.chars[at_index], true, at_line, at_column);
                }
                None => return Err(error),
            },
        };
        if !matches!(
            kind,
            Kind::Separator {
                semicolon: false,
                ..
            }
        ) {
            self.after_dot = kind == Kind::Dot;
        }
        if let (Kind::Separator { .. }, Some(at)) = (&kind, comment_column.or(crlf_column)) {
            column = at;
        }
        let text = &self.chars[start..self.position];
        let string_like = matches!(
            kind,
            Kind::String(_)
                | Kind::Interpolated { .. }
                | Kind::Charlist { .. }
                | Kind::Sigil { .. }
        ) || text.iter().any(|&c| c == '"' || c == '\'');
        // Placed at the character, as Elixir reports it while reading.
        if string_like && let Some((at_index, at_line, at_column)) = self.forbidden_since(start) {
            return forbidden_error(self.chars[at_index], true, at_line, at_column);
        }
        // A Prepend character joins the next cluster; before a delimiter, an
        // escape or an interpolation that changes how Elixir reads the string.
        let prepend_before_special = (0..text.len()).any(|index| {
            crate::lexer::grapheme::is_prepend(text[index])
                && text
                    .get(index + 1)
                    .is_none_or(|next| "\"'\\#/|)]}>".contains(*next))
        });
        if string_like && prepend_before_special {
            self.graphemes = true;
        }
        Ok(Token {
            kind,
            line,
            column,
            space_before,
            start,
            end: self.position,
            end_line: self.line,
            end_column: self.column,
        })
    }

    /// `%{}: x` and the other keyword keys Elixir's tokenizer reads before
    /// the operators and brackets they start with.
    fn special_keyword(&mut self) -> Option<Kind> {
        for key in [".", "<<>>", "%{}", "%", "{}", "..//"] {
            let length = key.chars().count();
            if self.starts_with(key)
                && self.peek(length) == Some(':')
                && self
                    .peek(length + 1)
                    .is_some_and(|c| matches!(c, ' ' | '\n' | '\t' | '\r'))
            {
                for _ in 0..=length {
                    self.advance();
                }
                return Some(Kind::KeywordKey(key.to_owned()));
            }
        }
        None
    }

    fn kind(&mut self, line: usize, column: usize) -> Result<Kind, ParseError> {
        let Some(c) = self.peek(0) else {
            return Ok(Kind::Eof);
        };
        // A version control conflict marker starting a line.
        if column == 1 && self.starts_with("<<<<<<<") {
            // Elixir's token is the rest of the marker's line.
            let marker: String = self.chars[self.position..]
                .iter()
                .take_while(|&&c| c != '\n' && c != '\r')
                .collect();
            return error_with(messages::VERSION_MARKER, &marker, line, column);
        }
        if let Some(key) = self.special_keyword() {
            return Ok(key);
        }
        // After `.`, an operator is a function name: the longest Elixir lists
        // for `.` (`IO.<<x` is `IO.<` before `<x`).
        if self.after_dot
            && let Some(operator) = DOT_OPERATORS
                .iter()
                .filter(|operator| self.starts_with(operator))
                .max_by_key(|operator| operator.len())
        {
            for _ in 0..operator.chars().count() {
                self.advance();
            }
            return Ok(Kind::Operator(operator));
        }
        let single = |kind: Kind, scanner: &mut Self| {
            scanner.advance();
            Ok(kind)
        };
        match c {
            '\n' => {
                self.advance();
                // `tokenize_eol/4`: the next line's indentation is its
                // leading spaces and tabs. After a `.`, `tokenize_dot/6`
                // skips the newline and keeps the indentation it had.
                if !self.after_dot {
                    self.indentation = self.chars[self.position..]
                        .iter()
                        .take_while(|&&c| c == ' ' || c == '\t')
                        .count();
                }
                Ok(Kind::Separator {
                    newlines: 1,
                    count: 1,
                    eol: true,
                    semicolon: false,
                    after_semicolon: 0,
                })
            }
            ';' => single(
                Kind::Separator {
                    newlines: 0,
                    count: 0,
                    eol: false,
                    semicolon: true,
                    after_semicolon: 0,
                },
                self,
            ),
            '(' => single(Kind::OpenParen, self),
            ')' => single(Kind::CloseParen, self),
            '[' => single(Kind::OpenBracket, self),
            ']' => single(Kind::CloseBracket, self),
            '{' => single(Kind::OpenBrace, self),
            '}' => single(Kind::CloseBrace, self),
            ',' => single(Kind::Comma, self),
            '%' => single(Kind::Percent, self),
            '"' => self.string(self.quoting(), line, column),
            '\'' => self.charlist(self.quoting(), line, column),
            '?' => self.character(line, column),
            '~' if self.peek(1).is_some_and(|c| c.is_ascii_alphabetic()) => {
                self.sigil(line, column)
            }
            // Elixir places an error in an atom's name counting from the
            // `:`, so an unexpected character after `:foo` is one column
            // left of it.
            ':' if self.peek(1).is_some_and(word::starts) => {
                self.advance();
                let word = self.word(line, column)?;
                let written = format!(":{}", self.written(word.length));
                self.warn_ambiguous_before_equals("atom", &written, line, column);
                Ok(Kind::Atom(word.name))
            }
            '.' if !self.starts_with("..") => single(Kind::Dot, self),
            c if c.is_ascii_digit() => self.number(line, column),
            c if identifier_start(c) || (!c.is_ascii() && word::starts(c)) => {
                self.identifier(line, column)
            }
            c if c.is_ascii_uppercase() => {
                let word = self.word(line, column)?;
                if self.keyword_colon() {
                    return Ok(Kind::KeywordKey(word.name));
                }
                if self.colon_without_space() {
                    return keyword_without_space(&word.name, line, column);
                }
                if word.at {
                    return invalid_character("alias", '@', &word.name, line, column);
                }
                // An alias holds only ASCII letters, digits and underscores;
                // Elixir names the first character of the source text below
                // `A` or beyond ASCII (a digit too, before the culprit).
                if word.punctuation || !word.ascii {
                    let source: String = self.chars[self.position - word.length..self.position]
                        .iter()
                        .collect();
                    let invalid = source
                        .chars()
                        .find(|&c| c < 'A' || u32::from(c) > 127)
                        .expect("an alias with punctuation or beyond ASCII");
                    return invalid_character(messages::ALIAS, invalid, &source, line, column);
                }
                Ok(Kind::Alias(word.name))
            }
            '<' if self.starts_with("<<")
                && !self.starts_with("<<<")
                && !self.starts_with("<<~") =>
            {
                self.advance();
                self.advance();
                Ok(Kind::OpenBits)
            }
            '>' if self.starts_with(">>") && !self.starts_with(">>>") => {
                self.advance();
                self.advance();
                Ok(Kind::CloseBits)
            }
            // `:+`, `:==`, `:%{}` and the other operator atoms; `:::` is `::`.
            ':' if self.operator_atom().is_some() => {
                let (written, name) = self.operator_atom().unwrap();
                if self.starts_with(":::") {
                    self.note_warning(line, column, warnings::TRIPLE_COLON_ATOM);
                }
                for _ in 0..=written.chars().count() {
                    self.advance();
                }
                Ok(Kind::Atom(name.to_owned()))
            }
            // `:"name"` and `:'name'`, which may interpolate.
            ':' if matches!(self.peek(1), Some('"' | '\'')) => {
                self.advance();
                let quoted = if self.peek(0) == Some('"') {
                    self.string(Quoting::Atom, line, column)?
                } else {
                    self.charlist(Quoting::Atom, line, column)?
                };
                match quoted {
                    Kind::String(name) => match String::from_utf8(name) {
                        Ok(name) => {
                            atom_from_quoted(&name, line, column).map(|()| Kind::Atom(name))
                        }
                        Err(_) => unsupported("atom that is not UTF-8", line, column),
                    },
                    Kind::Charlist {
                        codes,
                        parts,
                        heredoc: None,
                    } if parts.is_empty() => {
                        match codes
                            .into_iter()
                            .map(char::from_u32)
                            .collect::<Option<String>>()
                        {
                            Some(name) => {
                                atom_from_quoted(&name, line, column).map(|()| Kind::Atom(name))
                            }
                            None => unsupported("atom that is not text", line, column),
                        }
                    }
                    Kind::Interpolated {
                        parts,
                        heredoc: None,
                    } => Ok(Kind::InterpolatedAtom(parts, '"')),
                    Kind::Charlist {
                        parts,
                        heredoc: None,
                        ..
                    } => Ok(Kind::InterpolatedAtom(parts, '\'')),
                    _ => unsupported("interpolated or keyword atom", line, column),
                }
            }
            // Elixir's tokenizer reports a backslash that only a newline,
            // or nothing, follows.
            '\\' if matches!(&self.chars[self.position + 1..], [] | ['\n'] | ['\r', '\n']) => {
                error_with(messages::ESCAPE_AT_END, "", line, column)
            }
            _ => self.operator(c, line, column),
        }
    }

    /// The word at the current position, read as Elixir's String.Tokenizer
    /// reads it (see `word.rs`): letters, digits and underscores, `@`, and a
    /// final `?` or `!`; the caller checks what it accepts.
    fn word(&mut self, line: usize, column: usize) -> Result<Word, ParseError> {
        match word::word(&self.chars[self.position..]) {
            // The atom it makes may be at most 255 characters long.
            Ok(word) => {
                for _ in 0..word.length {
                    self.advance();
                }
                atom_from_identifier(&word.name, line, column).map(|()| word)
            }
            Err(WordError::Empty) => unsupported("this character", line, column),
            // Elixir suggests a simpler spelling of the word read so far,
            // or of the character alone, at that character, and otherwise
            // reports the character as an unexpected token.
            Err(WordError::Unexpected { offset, wrong }) => {
                let at = column + offset;
                let last = [wrong[wrong.len() - 1]];
                match super::suggestion::suggestion(&wrong)
                    .or_else(|| super::suggestion::suggestion(&last))
                {
                    Some(text) => Err(ParseError::Syntax(SyntaxError {
                        token: text,
                        ..SyntaxError::new(line, Some(at), "unexpected token: ")
                    })),
                    None => operator::unexpected_token(last[0], line, at),
                }
            }
            // Elixir places it at the word's last character when it can
            // suggest a simpler spelling, and at its start otherwise.
            Err(WordError::MixedScript(name)) => {
                let wrong: Vec<char> = name.chars().collect();
                let at = if super::suggestion::has_suggestion(&wrong) {
                    column + wrong.len() - 1
                } else {
                    column
                };
                // Elixir follows its breakdown of the scripts with the
                // suggestion, or else a pointer to more information.
                let more = super::suggestion::suggestion(&wrong)
                    .unwrap_or_else(|| messages::UNICODE_SYNTAX.to_owned());
                Err(ParseError::Syntax(SyntaxError {
                    message: Message::Pair(
                        messages::MIXED_SCRIPT.to_owned(),
                        messages::mixed_script(&wrong, word::scriptset) + &more,
                    ),
                    token: name,
                    ..SyntaxError::new(line, Some(at), "")
                }))
            }
        }
    }

    /// Whether `:` and whitespace follow, making the previous word a keyword key.
    fn keyword_colon(&mut self) -> bool {
        if self.peek(0) == Some(':')
            && self
                .peek(1)
                .is_none_or(|c| c == ' ' || c == '\n' || c == '\t' || c == '\r')
        {
            self.advance();
            return true;
        }
        false
    }

    /// `foo:bar`: after a word, a colon that is not `::` must be a keyword's,
    /// followed by whitespace, as Elixir's tokenizer requires.
    fn colon_without_space(&self) -> bool {
        self.peek(0) == Some(':')
            && self
                .peek(1)
                .is_some_and(|c| c != ':' && !matches!(c, ' ' | '\n' | '\t' | '\r'))
    }

    fn identifier(&mut self, line: usize, column: usize) -> Result<Kind, ParseError> {
        let word = self.word(line, column)?;
        let length = word.length;
        let name = word.name;
        if self.keyword_colon() {
            return Ok(Kind::KeywordKey(name));
        }
        if self.colon_without_space() {
            return keyword_without_space(&name, line, column);
        }
        if word.at {
            let kind = match word.kind {
                WordKind::Atom => "atom",
                _ => "identifier",
            };
            return invalid_character(kind, '@', &name, line, column);
        }
        // Names the quoted form reserves for its own nodes.
        if name == "__aliases__" || name == "__block__" {
            return error_with(messages::RESERVED_TOKEN, &name, line, column);
        }
        // An uppercase letter beyond ASCII starts only atom names: Elixir
        // reports that letter as an unexpected token.
        if word.kind == WordKind::Atom {
            let first = self.chars[self.position - word.length];
            return operator::unexpected_token(first, line, column);
        }
        Ok(match name.as_str() {
            "do" => Kind::Do,
            "end" => Kind::End,
            "fn" => Kind::Fn,
            "true" => Kind::True,
            "false" => Kind::False,
            "nil" => Kind::Nil,
            "else" => Kind::BlockKeyword("else"),
            "rescue" => Kind::BlockKeyword("rescue"),
            "catch" => Kind::BlockKeyword("catch"),
            "after" => Kind::BlockKeyword("after"),
            // A word operator before `/` names the operator (`&in/2`).
            word => match WORD_OPERATORS.iter().find(|&&operator| operator == word) {
                Some(_) if self.slash_follows() => Kind::Identifier(name),
                Some(operator) => Kind::Operator(operator),
                None => {
                    let written = self.written(length);
                    self.warn_ambiguous_before_equals("identifier", &written, line, column);
                    Kind::Identifier(name)
                }
            },
        })
    }

    /// The source of the `length` characters before the current position,
    /// as written.
    fn written(&self, length: usize) -> String {
        self.chars[self.position - length..self.position]
            .iter()
            .collect()
    }

    /// `maybe_warn_for_ambiguous_bang_before_equals/6`: a name ending in `!`
    /// or `?` directly before `=`.
    fn warn_ambiguous_before_equals(
        &mut self,
        what: &str,
        written: &str,
        line: usize,
        column: usize,
    ) {
        if self.peek(0) == Some('=')
            && let Some(message) = warnings::ambiguous_before_equals(what, written)
        {
            self.note_warning(line, column, message);
        }
    }
}
