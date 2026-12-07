//! Literal tokens as Elixir's tokenizer gives them: numbers with their
//! original text, atoms and keywords with theirs or their quote, strings,
//! charlists and sigils with their parts, an interpolation as the
//! positions of its `#` and `}` and its own tokens.

use crate::lexer::{Kind, Part, Token};
use crate::parse::ParseError;
use crate::term::{Integer, Term};

/// The source, by character, for what a token's kind does not record:
/// its original text, its quote, whether a string is a heredoc.
pub(super) struct Source<'a> {
    chars: Vec<char>,
    lines: Vec<&'a str>,
}

impl<'a> Source<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Source {
            chars: text.chars().collect(),
            lines: text.split('\n').collect(),
        }
    }

    pub(super) fn char_at(&self, at: usize) -> Option<char> {
        self.chars.get(at).copied()
    }

    pub(super) fn text(&self, start: usize, end: usize) -> String {
        self.chars[start.min(end)..end.min(self.chars.len())]
            .iter()
            .collect()
    }

    pub(super) fn charlist(&self, start: usize, end: usize) -> Term {
        charlist(&self.text(start, end))
    }

    fn begins(&self, at: usize, text: &str) -> bool {
        text.chars()
            .enumerate()
            .all(|(k, c)| self.char_at(at + k) == Some(c))
    }

    /// The first `;` on the lines after `line`, past white space, newlines
    /// and comments.
    pub(super) fn semicolon_after(&self, line: usize) -> Option<(usize, usize)> {
        for (index, text) in self.lines.iter().enumerate().skip(line) {
            for (column, c) in text.chars().enumerate() {
                match c {
                    ';' => return Some((index + 1, column + 1)),
                    ' ' | '\t' | '\r' => {}
                    '#' => break,
                    _ => return None,
                }
            }
        }
        None
    }
}

pub(super) fn charlist(text: &str) -> Term {
    Term::list(text.chars().map(|c| Term::int(c as i64)).collect())
}

fn nil() -> Term {
    Term::atom("nil")
}

/// A name's original text, which Elixir's tokenizer records for words
/// (`~c"foo"`) and not for operators (`:+`, `+: 1`).
fn word_text(name: &str) -> Term {
    match name.chars().next() {
        Some(c) if c.is_alphabetic() || c == '_' => charlist(name),
        _ => nil(),
    }
}

type Nested<'n> = &'n dyn Fn(&[Token]) -> Result<Vec<Term>, ParseError>;

fn location(line: usize, column: usize) -> Term {
    Term::tuple(vec![
        Term::int(line as i64),
        Term::int(column as i64),
        nil(),
    ])
}

/// A string's parts: text as binaries, an interpolation as
/// `{{Line, Column, nil}, {Line, Column, nil}, Tokens}` at its `#` and `}`.
fn parts(parts: &[Part], nested: Nested) -> Result<Term, ParseError> {
    let mut items = Vec::new();
    for part in parts {
        items.push(match part {
            Part::Text(bytes) => Term::Binary(bytes.clone()),
            Part::Code {
                line,
                column,
                close_line,
                close_column,
                tokens,
            } => Term::tuple(vec![
                location(*line, *column),
                location(*close_line, *close_column),
                Term::list(nested(tokens)?),
            ]),
        });
    }
    Ok(Term::list(items))
}

fn unsupported<T>(what: &str, token: &Token) -> Result<T, ParseError> {
    Err(ParseError::Unsupported(format!(
        "{what} at {}:{}",
        token.line, token.column
    )))
}

/// A literal's category, the third element of its location and the
/// elements after its location.
pub(super) fn literal(
    kind: &Kind,
    token: &Token,
    source: &Source,
    nested: Nested,
) -> Result<(&'static str, Term, Vec<Term>), ParseError> {
    let quote = |at: usize| source.char_at(at).filter(|c| matches!(c, '"' | '\''));
    let heredoc = |delimiter: &str| source.begins(token.start, delimiter);
    Ok(match kind {
        Kind::KeywordKey(name) => match quote(token.start) {
            Some(q) => ("kw_identifier", Term::int(q as i64), vec![Term::atom(name)]),
            None => ("kw_identifier", word_text(name), vec![Term::atom(name)]),
        },
        Kind::InterpolatedKey(items, q) => (
            "kw_identifier_unsafe",
            Term::int(*q as i64),
            vec![parts(items, nested)?],
        ),
        Kind::Alias(name) => ("alias", charlist(name), vec![Term::atom(name)]),
        Kind::Atom(name) => match quote(token.start + 1) {
            Some(q) => ("atom_quoted", Term::int(q as i64), vec![Term::atom(name)]),
            None => ("atom", word_text(name), vec![Term::atom(name)]),
        },
        Kind::InterpolatedAtom(items, q) => (
            "atom_unsafe",
            Term::int(*q as i64),
            vec![parts(items, nested)?],
        ),
        Kind::Integer(value) if source.char_at(token.start) == Some('?') => (
            "char",
            source.charlist(token.start, token.end),
            vec![Term::Integer(value.clone())],
        ),
        Kind::Integer(value) => (
            "int",
            Term::Integer(value.clone()),
            vec![source.charlist(token.start, token.end)],
        ),
        Kind::Float(value) => (
            "flt",
            Term::Float(*value),
            vec![source.charlist(token.start, token.end)],
        ),
        // A heredoc's indentation is its closing `"""`'s, the token's last
        // three characters.
        Kind::String(bytes) if heredoc("\"\"\"") => (
            "bin_heredoc",
            nil(),
            vec![
                Term::int(token.end_column.saturating_sub(4) as i64),
                Term::list(vec![Term::Binary(bytes.clone())]),
            ],
        ),
        Kind::String(bytes) => (
            "bin_string",
            nil(),
            vec![Term::list(vec![Term::Binary(bytes.clone())])],
        ),
        Kind::Interpolated {
            parts: items,
            heredoc: None,
        } => ("bin_string", nil(), vec![parts(items, nested)?]),
        Kind::Interpolated {
            parts: items,
            heredoc: Some(indentation),
        } => (
            "bin_heredoc",
            nil(),
            vec![Term::int(*indentation as i64), parts(items, nested)?],
        ),
        Kind::Charlist {
            codes,
            parts: items,
            heredoc: indentation,
        } => {
            let parts = if items.is_empty() {
                let text: String = codes.iter().filter_map(|&c| char::from_u32(c)).collect();
                Term::list(vec![Term::Binary(text.into_bytes())])
            } else {
                parts(items, nested)?
            };
            match indentation {
                None => ("list_string", nil(), vec![parts]),
                Some(n) => ("list_heredoc", nil(), vec![Term::int(*n as i64), parts]),
            }
        }
        Kind::Sigil {
            name,
            delimiter,
            parts: items,
            modifiers,
            indentation,
        } => (
            "sigil",
            Term::tuple(vec![
                Term::int(token.end_line as i64),
                Term::int(token.end_column as i64),
            ]),
            vec![
                Term::atom(&format!("sigil_{name}")),
                parts(items, nested)?,
                charlist(modifiers),
                indentation.map_or(nil(), |n| Term::int(n as i64)),
                Term::Binary(delimiter.as_bytes().to_vec()),
            ],
        ),
        _ => return unsupported("a token with no Elixir counterpart", token),
    })
}

/// A count as an `i64`, where Elixir's counts always fit.
pub(super) fn small(value: &Term) -> Option<i64> {
    match value {
        Term::Integer(Integer::Small(n)) => Some(*n),
        _ => None,
    }
}
