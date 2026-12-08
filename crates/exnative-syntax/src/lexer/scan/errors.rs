//! The errors the scanner reports: Elixir's error at a position with its
//! message and token, a missing terminator with its metadata, and the
//! scanner's own descriptions of input it rejects or does not support yet.
//! The wording is Elixir's, from `messages.rs`.

use crate::errors::{Message, SyntaxError};
use crate::lexer::messages;
use crate::parse::ParseError;
use crate::term::Term;

/// Text whose end Elixir reports missing (`interpolation_format/7`): its
/// opening and closing delimiters, what Elixir calls it, and where it starts.
pub(super) struct Opened {
    opening: String,
    closing: String,
    what: String,
    line: usize,
    column: usize,
}

impl Opened {
    pub(super) fn new(
        opening: impl Into<String>,
        closing: impl Into<String>,
        what: impl Into<String>,
        line: usize,
        column: usize,
    ) -> Opened {
        Opened {
            opening: opening.into(),
            closing: closing.into(),
            what: what.into(),
            line,
            column,
        }
    }

    /// A `"""` or `'''` heredoc.
    pub(super) fn heredoc(quote: char, line: usize, column: usize) -> Opened {
        let delimiter = quote.to_string().repeat(3);
        Opened::new(delimiter.clone(), delimiter, "heredoc", line, column)
    }

    /// The input ended at `end_line`:`end_column` with the text open.
    pub(super) fn unterminated<T>(
        &self,
        end_line: usize,
        end_column: usize,
    ) -> Result<T, ParseError> {
        self.missing(
            &messages::missing_terminator(&self.closing),
            end_line,
            end_column,
        )
    }

    /// The input ended inside an interpolation of the text.
    pub(super) fn unterminated_interpolation<T>(
        &self,
        end_line: usize,
        end_column: usize,
    ) -> Result<T, ParseError> {
        self.missing(
            messages::MISSING_INTERPOLATION_TERMINATOR,
            end_line,
            end_column,
        )
    }

    fn missing<T>(
        &self,
        message: &str,
        end_line: usize,
        end_column: usize,
    ) -> Result<T, ParseError> {
        let int = |n: usize| Term::int(n as i64);
        Err(ParseError::Syntax(SyntaxError {
            meta: vec![
                ("opening_delimiter", Term::atom(&self.opening)),
                ("expected_delimiter", Term::atom(&self.closing)),
                ("line", int(self.line)),
                ("column", int(self.column)),
                ("end_line", int(end_line)),
                ("end_column", int(end_column)),
            ],
            message: Message::Text(format!(
                "{message}{}",
                messages::starting_at(&self.what, self.line)
            )),
            token: String::new(),
        }))
    }
}

/// Elixir's error with `message` and `token` at `line`:`column`.
pub(super) fn error_with<T>(
    message: &str,
    token: &str,
    line: usize,
    column: usize,
) -> Result<T, ParseError> {
    Err(ParseError::Syntax(SyntaxError {
        token: token.to_owned(),
        ..SyntaxError::new(line, Some(column), message)
    }))
}

/// Elixir's limit on an atom made from an identifier (`unsafe_to_atom/4`
/// with a list): at most 255 characters. The token is the atom's text.
pub(super) fn atom_from_identifier(
    name: &str,
    line: usize,
    column: usize,
) -> Result<(), ParseError> {
    match name.chars().count() > 255 {
        true => error_with(messages::ATOM_LENGTH, name, line, column),
        false => Ok(()),
    }
}

/// The same limit on an atom made from quoted text, which Elixir unescapes
/// into a binary and so counts in UTF-8 bytes: a quoted atom, keyword key
/// or function name.
pub(super) fn atom_from_quoted(name: &str, line: usize, column: usize) -> Result<(), ParseError> {
    match name.len() > 255 {
        true => error_with(messages::ATOM_LENGTH, name, line, column),
        false => Ok(()),
    }
}

/// The limit for quoted text that names a function (`is_name`), as UTF-8;
/// Elixir reports other bytes as an encoding error, which the parser does
/// not handle here.
pub(super) fn atom_from_name(
    is_name: bool,
    bytes: &[u8],
    line: usize,
    column: usize,
) -> Result<(), ParseError> {
    match std::str::from_utf8(bytes) {
        Ok(name) if is_name => atom_from_quoted(name, line, column),
        _ => Ok(()),
    }
}

/// `invalid_character_error/2` of Elixir's tokenizer, for `c` in `what`.
pub(super) fn invalid_character<T>(
    what: &str,
    c: char,
    token: &str,
    line: usize,
    column: usize,
) -> Result<T, ParseError> {
    error_with(&messages::invalid_character(what, c), token, line, column)
}

/// A keyword whose `:` a space does not follow.
pub(super) fn keyword_without_space<T>(
    name: &str,
    line: usize,
    column: usize,
) -> Result<T, ParseError> {
    let token = format!("{name}:");
    error_with(messages::KEYWORD_WITHOUT_SPACE, &token, line, column)
}

/// Input Elixir's grammar rejects, at `line`:`column`.
pub(super) fn syntax<T>(what: &str, line: usize, column: usize) -> Result<T, ParseError> {
    Err(ParseError::Syntax(SyntaxError::new(
        line,
        Some(column),
        what,
    )))
}

/// Elixir's error for a forbidden character `c` in a string or a comment:
/// a bidirectional formatting control or a line break other than LF and
/// CRLF, its token the escaped form; in a string the message also suggests
/// that form.
pub(super) fn forbidden_error<T>(
    c: char,
    in_string: bool,
    line: usize,
    column: usize,
) -> Result<T, ParseError> {
    let (prefix, suffix, token) = messages::forbidden(c, in_string);
    let message = match suffix {
        Some(suffix) => Message::Pair(prefix, suffix),
        None => Message::Text(prefix),
    };
    Err(ParseError::Syntax(SyntaxError {
        message,
        token,
        ..SyntaxError::new(line, Some(column), "")
    }))
}

pub(super) fn unsupported<T>(what: &str, line: usize, column: usize) -> Result<T, ParseError> {
    Err(ParseError::Unsupported(format!(
        "{what} at {line}:{column}"
    )))
}
