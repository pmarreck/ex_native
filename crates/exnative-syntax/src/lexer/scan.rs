//! Character-level scanning into tokens.

mod number;
mod sigil;
mod text;

use super::{Kind, Token};
use crate::parse::ParseError;

/// Operators by spelling, longest first so the first prefix match wins.
const OPERATORS: &[&str] = &[
    "^^^", "===", "!==", "<<<", ">>>", "<<~", "~>>", "<~>", "|||", "&&&", "+++", "---", "...",
    "<|>", "==", "!=", "=~", "<=", ">=", "&&", "||", "|>", "<>", "++", "--", "..", "::", "->",
    "<-", "=>", "\\\\", "**", "<~", "~>", "//", "+", "-", "*", "/", "=", "<", ">", "!", "^", "&",
    "|", "@",
];

/// The operator names an atom may take after `:` without quotes, longest
/// first as Elixir's tokenizer tries them: the special forms, then three-,
/// two- and one-character operators. `:::` is the atom `::`.
const ATOM_OPERATORS: &[(&str, &str)] = &[
    ("<<>>", "<<>>"),
    ("..//", "..//"),
    ("%{}", "%{}"),
    ("{}", "{}"),
    ("%", "%"),
    ("~~~", "~~~"),
    ("===", "==="),
    ("!==", "!=="),
    ("&&&", "&&&"),
    ("|||", "|||"),
    ("<<<", "<<<"),
    (">>>", ">>>"),
    ("~>>", "~>>"),
    ("<<~", "<<~"),
    ("<~>", "<~>"),
    ("<|>", "<|>"),
    ("^^^", "^^^"),
    ("+++", "+++"),
    ("---", "---"),
    ("...", "..."),
    ("==", "=="),
    ("=~", "=~"),
    ("!=", "!="),
    ("<=", "<="),
    (">=", ">="),
    ("&&", "&&"),
    ("||", "||"),
    ("|>", "|>"),
    ("~>", "~>"),
    ("<~", "<~"),
    ("<-", "<-"),
    ("\\\\", "\\\\"),
    ("++", "++"),
    ("--", "--"),
    ("<>", "<>"),
    ("**", "**"),
    ("->", "->"),
    ("..", ".."),
    ("@", "@"),
    ("!", "!"),
    ("^", "^"),
    ("&", "&"),
    ("+", "+"),
    ("-", "-"),
    ("*", "*"),
    ("/", "/"),
    ("<", "<"),
    (">", ">"),
    ("=", "="),
    ("|", "|"),
    (".", "."),
];

/// Reserved words that are operators.
const WORD_OPERATORS: &[&str] = &["when", "and", "or", "not", "in"];

pub struct Scanner<'a> {
    chars: Vec<char>,
    position: usize,
    line: usize,
    column: usize,
    _source: &'a str,
    /// Set when a comment is skipped; the tokenizer clears it.
    pub comment: bool,
    /// Set when a string-like literal may hold a grapheme cluster of several
    /// code points before a recorded column (see `columns_need_graphemes`).
    pub graphemes: bool,
}

/// Input Elixir's grammar rejects, at `line`:`column`.
fn syntax<T>(what: &str, line: usize, column: usize) -> Result<T, ParseError> {
    Err(ParseError::Syntax(format!("{what} at {line}:{column}")))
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

/// Whether a string-like literal's columns may depend on grapheme clusters.
/// Inside such literals Elixir advances the column once per extended
/// grapheme cluster, and every code point that can join a cluster is at
/// U+0300 or above, so counting code points is exact unless such a code
/// point sits on a line where a later column is recorded: before an
/// interpolation, or on the literal's last line (its end, and what follows).
pub fn columns_need_graphemes(text: &[char]) -> bool {
    let mut wide = false;
    for (index, &c) in text.iter().enumerate() {
        match c {
            '\n' => wide = false,
            '#' if wide && text.get(index + 1) == Some(&'{') => return true,
            c if c as u32 >= 0x300 => wide = true,
            _ => {}
        }
    }
    wide
}

fn unsupported<T>(what: &str, line: usize, column: usize) -> Result<T, ParseError> {
    Err(ParseError::Unsupported(format!(
        "{what} at {line}:{column}"
    )))
}

fn identifier_start(c: char) -> bool {
    c.is_ascii_lowercase() || c == '_'
}

fn identifier_continue(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

impl<'a> Scanner<'a> {
    /// A scanner over `chars` that starts counting at `line` and `column`.
    fn at(chars: Vec<char>, line: usize, column: usize) -> Scanner<'static> {
        Scanner {
            chars,
            position: 0,
            line,
            column,
            _source: "",
            comment: false,
            graphemes: false,
        }
    }

    pub fn new(source: &'a str) -> Self {
        Self {
            chars: source.chars().collect(),
            position: 0,
            line: 1,
            column: 1,
            _source: source,
            comment: false,
            graphemes: false,
        }
    }

    fn peek(&self, offset: usize) -> Option<char> {
        self.chars.get(self.position + offset).copied()
    }

    fn advance(&mut self) -> Option<char> {
        let c = self.peek(0)?;
        self.position += 1;
        if c == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        Some(c)
    }

    fn starts_with(&self, text: &str) -> bool {
        text.chars()
            .enumerate()
            .all(|(index, c)| self.peek(index) == Some(c))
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
                // newline after one is positioned at its `#`.
                Some('#') => {
                    self.comment = true;
                    comment_column.get_or_insert(self.column);
                    while self.peek(0).is_some_and(|c| c != '\n') {
                        if forbidden(&self.chars, self.position) {
                            return syntax(
                                "a forbidden character in a comment",
                                self.line,
                                self.column,
                            );
                        }
                        self.advance();
                    }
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
        let kind = self.kind(line, column)?;
        if let (Kind::Separator { .. }, Some(at)) = (&kind, comment_column.or(crlf_column)) {
            column = at;
        }
        let text = &self.chars[start..self.position];
        let string_like = matches!(
            kind,
            Kind::String(_) | Kind::Interpolated { .. } | Kind::Sigil { .. }
        ) || text.iter().any(|&c| c == '"' || c == '\'');
        if string_like && (0..text.len()).any(|index| forbidden(text, index)) {
            return syntax("a forbidden character in a string", line, column);
        }
        if string_like && columns_need_graphemes(text) {
            self.graphemes = true;
        }
        Ok(Token {
            kind,
            line,
            column,
            space_before,
        })
    }

    fn kind(&mut self, line: usize, column: usize) -> Result<Kind, ParseError> {
        let Some(c) = self.peek(0) else {
            return Ok(Kind::Eof);
        };
        let single = |kind: Kind, scanner: &mut Self| {
            scanner.advance();
            Ok(kind)
        };
        match c {
            '\n' => single(
                Kind::Separator {
                    newlines: 1,
                    count: 1,
                    eol: true,
                    semicolon: false,
                },
                self,
            ),
            ';' => single(
                Kind::Separator {
                    newlines: 0,
                    count: 0,
                    eol: false,
                    semicolon: true,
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
            '"' => self.string(line, column),
            '?' => self.character(line, column),
            '~' if self.peek(1).is_some_and(|c| c.is_ascii_alphabetic()) => {
                self.sigil(line, column)
            }
            ':' if self
                .peek(1)
                .is_some_and(|c| identifier_start(c) || c.is_ascii_uppercase()) =>
            {
                self.advance();
                let name = self.word();
                if name.ends_with('@') || self.peek(0) == Some(':') && self.peek(1) != Some(':') {
                    return unsupported("unusual atom", line, column);
                }
                Ok(Kind::Atom(name))
            }
            '.' if !self.starts_with("..") => single(Kind::Dot, self),
            c if c.is_ascii_digit() => self.number(line, column),
            c if identifier_start(c) => self.identifier(line, column),
            c if c.is_ascii_uppercase() => {
                let name = self.word();
                if self.keyword_colon() {
                    return Ok(Kind::KeywordKey(name));
                }
                // An alias holds only ASCII letters, digits and underscores.
                if name.contains('@') || name.ends_with(['?', '!']) {
                    return syntax("an invalid character in an alias", line, column);
                }
                Ok(Kind::Alias(name))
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
                for _ in 0..=written.chars().count() {
                    self.advance();
                }
                Ok(Kind::Atom(name.to_owned()))
            }
            ':' if self.peek(1) == Some('"') => {
                self.advance();
                match self.string(line, column)? {
                    Kind::String(name) => Ok(Kind::Atom(name)),
                    Kind::Interpolated {
                        parts,
                        heredoc: None,
                    } => Ok(Kind::InterpolatedAtom(parts)),
                    _ => unsupported("interpolated or keyword atom", line, column),
                }
            }
            _ => {
                for operator in OPERATORS {
                    if self.starts_with(operator) {
                        for _ in 0..operator.chars().count() {
                            self.advance();
                        }
                        // `==: x` is a keyword pair; `&+/2` names the operator.
                        if self.keyword_colon() {
                            return Ok(Kind::KeywordKey(operator.to_string()));
                        }
                        if self.slash_follows() {
                            return Ok(Kind::Identifier(operator.to_string()));
                        }
                        return Ok(Kind::Operator(operator));
                    }
                }
                unsupported(&format!("character {c:?}"), line, column)
            }
        }
    }

    /// The operator atom after the `:` at the current position: how it is
    /// written (without the `:`) and the atom's name.
    fn operator_atom(&self) -> Option<(&'static str, &'static str)> {
        if self.starts_with(":::") {
            return Some(("::", "::"));
        }
        ATOM_OPERATORS.iter().copied().find(|(written, _)| {
            written
                .chars()
                .enumerate()
                .all(|(index, c)| self.peek(index + 1) == Some(c))
        })
    }

    /// Letters, digits and underscores, with a trailing `?` or `!`, and `@`
    /// for atoms; the caller checks what it accepts.
    fn word(&mut self) -> String {
        let mut name = String::new();
        while let Some(c) = self.peek(0).filter(|&c| identifier_continue(c) || c == '@') {
            name.push(c);
            self.advance();
        }
        if let Some(c) = self.peek(0).filter(|&c| c == '?' || c == '!') {
            name.push(c);
            self.advance();
        }
        name
    }

    /// Whether `/` follows, after any spaces: an operator there is named, as
    /// in a capture (`&+/2`), not applied.
    fn slash_follows(&self) -> bool {
        let mut index = 0;
        while matches!(self.peek(index), Some(' ' | '\t')) {
            index += 1;
        }
        self.peek(index) == Some('/')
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

    fn identifier(&mut self, line: usize, column: usize) -> Result<Kind, ParseError> {
        let name = self.word();
        if self.keyword_colon() {
            return Ok(Kind::KeywordKey(name));
        }
        if name.contains('@') {
            return syntax("an invalid character @ in an identifier", line, column);
        }
        // Names the quoted form reserves for its own nodes.
        if name == "__aliases__" || name == "__block__" {
            return syntax("a reserved token", line, column);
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
                None => Kind::Identifier(name),
            },
        })
    }
}
