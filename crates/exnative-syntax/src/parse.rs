//! The entry point matching `Code.string_to_quoted/2`: the tokenizer, then
//! the parser on the tables generated from Elixir's grammar (decision 0013).

use crate::term::Term;
use crate::{elixir_tokens, lalr, lexer};

/// The Unicode version of the grapheme rules, which follow pinned OTP.
pub const UNICODE_VERSION: &str = crate::lexer::UNICODE_VERSION;

/// The Unicode version of the identifier rules, which follow pinned Elixir.
pub const IDENTIFIER_UNICODE_VERSION: &str = crate::lexer::IDENTIFIER_UNICODE_VERSION;

/// The Unicode version of the normalization data, which is pinned OTP's.
pub const NFC_UNICODE_VERSION: &str = crate::lexer::NFC_UNICODE_VERSION;

/// The options of `Code.string_to_quoted/2` the frontend uses.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    pub columns: bool,
    pub token_metadata: bool,
}

#[derive(Debug, PartialEq)]
pub enum ParseError {
    /// Input this parser does not handle yet. Never a guess at the result.
    Unsupported(String),
    /// Input Elixir rejects. The text ends with the line and column, or only
    /// the line, where Elixir reports the error; the message before them is
    /// not always Elixir's.
    Syntax(String),
}

/// Parses Elixir source into quoted expressions.
pub fn string_to_quoted(source: &str, _file: &str, options: Options) -> Result<Term, ParseError> {
    let (tokens, graphemes) = lexer::tokenize_noting_graphemes(source)?;
    if graphemes && options.columns {
        return Err(ParseError::Unsupported(
            "columns after a Prepend character in a string at 1:1".into(),
        ));
    }
    let tokens = elixir_tokens::from_tokens(&tokens, source)?;
    lalr::parse(tokens, options)
}
