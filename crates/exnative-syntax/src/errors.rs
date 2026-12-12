//! Syntax errors as pinned Elixir reports them. `Code.string_to_quoted/2`
//! returns `{:error, {meta, message, token}}`: `meta` a keyword list holding
//! `line` and `column`, or only `line` when Elixir raises the error from a
//! node's metadata without the `columns` option, and for some errors more
//! keys; `message` a binary or a `{prefix, suffix}` pair; `token` a binary.
//! This parser's syntax errors carry the same three parts, so they can be
//! compared with Elixir's whole.

use crate::term::{Integer, Term};
use std::fmt;

/// A line, and a column when the error names one.
pub type Position = (usize, Option<usize>);

/// A syntax error: Elixir's `{meta, message, token}`.
#[derive(Clone, Debug, PartialEq)]
pub struct SyntaxError {
    /// The metadata, in Elixir's order: `line`, `column` where Elixir names
    /// one, and any other keys.
    pub meta: Vec<(&'static str, Term)>,
    pub message: Message,
    pub token: String,
}

/// An error's message: text before the token, or a prefix and a suffix
/// around it.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    Text(String),
    Pair(String, String),
}

impl SyntaxError {
    /// An error at `line` and, where Elixir names one, `column`, with an
    /// empty token.
    pub fn new(line: usize, column: Option<usize>, message: impl Into<String>) -> SyntaxError {
        let mut meta = vec![("line", Term::int(line as i64))];
        if let Some(column) = column {
            meta.push(("column", Term::int(column as i64)));
        }
        SyntaxError {
            meta,
            message: Message::Text(message.into()),
            token: String::new(),
        }
    }

    /// The line and column the metadata names.
    pub fn position(&self) -> Option<Position> {
        let field = |name: &str| {
            self.meta.iter().find_map(|(key, value)| match value {
                Term::Integer(Integer::Small(value)) if *key == name => {
                    usize::try_from(*value).ok()
                }
                _ => None,
            })
        };
        Some((field("line")?, field("column")))
    }

    /// The error as `Code.string_to_quoted/2` returns it, inside `:error`.
    pub fn to_term(&self) -> Term {
        let message = match &self.message {
            Message::Text(text) => Term::binary(text),
            Message::Pair(prefix, suffix) => {
                Term::tuple(vec![Term::binary(prefix), Term::binary(suffix)])
            }
        };
        Term::tuple(vec![
            Term::keywords(self.meta.clone()),
            message,
            Term::binary(&self.token),
        ])
    }
}

/// The message with its token in place, then the position, as
/// ` at LINE:COLUMN` or ` at LINE`.
impl fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.message {
            Message::Text(text) => write!(f, "{text}{}", self.token)?,
            Message::Pair(prefix, suffix) => write!(f, "{prefix}{}{suffix}", self.token)?,
        }
        match self.position() {
            Some((line, Some(column))) => write!(f, " at {line}:{column}"),
            Some((line, None)) => write!(f, " at {line}"),
            None => Ok(()),
        }
    }
}

/// The line and column of an error `Code.string_to_quoted/2` returned, from
/// the `line` and `column` of its metadata. `None` for another shape.
pub fn elixir_position(reason: &Term) -> Option<Position> {
    let Term::Tuple(parts) = reason else {
        return None;
    };
    let [Term::List { items, tail: None }, _, _] = parts.as_slice() else {
        return None;
    };
    let field = |name: &str| {
        items.iter().find_map(|item| match item {
            Term::Tuple(pair) if pair.len() == 2 && pair[0] == Term::atom(name) => match &pair[1] {
                Term::Integer(Integer::Small(value)) => usize::try_from(*value).ok(),
                _ => None,
            },
            _ => None,
        })
    };
    Some((field("line")?, field("column")))
}

/// The message of the `UnicodeConversionError` that Elixir raises
/// converting `bytes`, which are not UTF-8, with
/// `elixir_utils:characters_to_list/1`, for a quoted atom or a charlist.
/// From the first byte where they stop being UTF-8, on which Erlang and
/// Rust agree, the rest is `incomplete` when it ends the input inside a
/// sequence whose lead byte (0xC0 to 0xF7) the bytes after it so far
/// continue, as Erlang's `unicode` module judges, even where no complete
/// sequence could be valid, and `invalid` otherwise. It is printed as
/// `inspect/1` prints a binary: its bytes in decimal, at most 200 of them.
pub(crate) fn unicode_conversion_message(bytes: &[u8]) -> String {
    let at = std::str::from_utf8(bytes).map_or_else(|error| error.valid_up_to(), |_| bytes.len());
    let rest = &bytes[at..];
    let needed = match rest.first() {
        Some(0xC0..=0xDF) => 1,
        Some(0xE0..=0xEF) => 2,
        Some(0xF0..=0xF7) => 3,
        _ => 0,
    };
    let incomplete =
        needed > 0 && rest.len() <= needed && rest[1..].iter().all(|byte| byte & 0xC0 == 0x80);
    let kind = if incomplete { "incomplete" } else { "invalid" };
    let mut shown: Vec<String> = rest.iter().take(200).map(u8::to_string).collect();
    if rest.len() > 200 {
        shown.push("...".to_owned());
    }
    format!("{kind} encoding starting at <<{}>>", shown.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_an_invalid_encoding_as_erlang_and_elixir_do() {
        // Each as :unicode.characters_to_list/1 classified it, measured over
        // every input of one and two bytes and the edges of three and four.
        let cases: [(&[u8], &str); 13] = [
            (&[0xFF], "invalid encoding starting at <<255>>"),
            (&[0x80], "invalid encoding starting at <<128>>"),
            (
                &[0x41, 0xFF, 0x42],
                "invalid encoding starting at <<255, 66>>",
            ),
            (&[0xC0], "incomplete encoding starting at <<192>>"),
            (&[0xC0, 0x80], "invalid encoding starting at <<192, 128>>"),
            (
                &[0xE0, 0x80],
                "incomplete encoding starting at <<224, 128>>",
            ),
            (
                &[0xE0, 0x80, 0x80],
                "invalid encoding starting at <<224, 128, 128>>",
            ),
            (
                &[0xED, 0xA0, 0x80],
                "invalid encoding starting at <<237, 160, 128>>",
            ),
            (
                &[0x61, 0xE2, 0x82],
                "incomplete encoding starting at <<226, 130>>",
            ),
            (
                &[0xE2, 0x82, 0x41],
                "invalid encoding starting at <<226, 130, 65>>",
            ),
            (
                &[0xF4, 0x90, 0x80],
                "incomplete encoding starting at <<244, 144, 128>>",
            ),
            (
                &[0xF4, 0x90, 0x80, 0x80],
                "invalid encoding starting at <<244, 144, 128, 128>>",
            ),
            (&[0xF8], "invalid encoding starting at <<248>>"),
        ];
        for (bytes, message) in cases {
            assert_eq!(unicode_conversion_message(bytes), message, "{bytes:?}");
        }
        // inspect/1 prints 200 bytes of a binary, then `...`.
        let all = format!("<<{}>>", vec!["255"; 200].join(", "));
        assert!(unicode_conversion_message(&[0xFF; 200]).ends_with(&all));
        let cut = format!("<<{}, ...>>", vec!["255"; 200].join(", "));
        assert!(unicode_conversion_message(&[0xFF; 201]).ends_with(&cut));
    }

    fn reason(meta: Vec<(&str, Term)>) -> Term {
        Term::tuple(vec![
            Term::keywords(meta),
            Term::binary("syntax error before: "),
            Term::binary("'}'"),
        ])
    }

    #[test]
    fn reads_the_line_and_column_of_elixirs_metadata() {
        let error = reason(vec![("line", Term::int(1)), ("column", Term::int(6))]);
        assert_eq!(elixir_position(&error), Some((1, Some(6))));
        // Delimiter errors carry more metadata around the position.
        let error = reason(vec![
            ("opening_delimiter", Term::atom("\"")),
            ("line", Term::int(2)),
            ("column", Term::int(1)),
            ("end_line", Term::int(3)),
        ]);
        assert_eq!(elixir_position(&error), Some((2, Some(1))));
        // An error raised from a node's metadata without columns.
        let line_only = reason(vec![("line", Term::int(1))]);
        assert_eq!(elixir_position(&line_only), Some((1, None)));
        assert_eq!(
            elixir_position(&reason(vec![("column", Term::int(1))])),
            None
        );
        assert_eq!(elixir_position(&Term::atom("error")), None);
    }

    #[test]
    fn builds_elixirs_reason_and_reads_it_back() {
        let error = SyntaxError {
            token: "'}'".to_owned(),
            message: Message::Text("syntax error before: ".to_owned()),
            ..SyntaxError::new(1, Some(6), "")
        };
        assert_eq!(
            error.to_term(),
            reason(vec![("line", Term::int(1)), ("column", Term::int(6))])
        );
        assert_eq!(elixir_position(&error.to_term()), error.position());
        assert_eq!(error.to_string(), "syntax error before: '}' at 1:6");
        // A pair surrounds the token; a line alone has no column.
        let pair = SyntaxError {
            message: Message::Pair("unexpected reserved word: ".into(), ". Hint".into()),
            token: "end".into(),
            ..SyntaxError::new(7, None, "")
        };
        assert_eq!(pair.position(), Some((7, None)));
        assert_eq!(pair.to_string(), "unexpected reserved word: end. Hint at 7");
    }
}
