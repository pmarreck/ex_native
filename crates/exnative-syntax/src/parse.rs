//! The entry point matching `Code.string_to_quoted/2`: the tokenizer, then
//! the parser on the tables generated from Elixir's grammar (decision 0013).

use crate::term::Term;
use crate::warnings::Warning;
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
    /// Input Elixir rejects, at Elixir's line and column; the message and
    /// token are not always Elixir's yet.
    Syntax(crate::errors::SyntaxError),
}

/// Parses Elixir source into quoted expressions.
pub fn string_to_quoted(source: &str, file: &str, options: Options) -> Result<Term, ParseError> {
    string_to_quoted_with_warnings(source, file, options).0
}

/// Parses Elixir source into quoted expressions, with the warnings
/// `Code.string_to_quoted/2` would emit, in its order: the tokenizer's
/// whenever tokenizing succeeds, then the parser's when parsing succeeds
/// (src/warnings.rs). The comparison lists the inputs whose warnings the
/// parser still lacks.
pub fn string_to_quoted_with_warnings(
    source: &str,
    _file: &str,
    options: Options,
) -> (Result<Term, ParseError>, Vec<Warning>) {
    let (tokens, graphemes, mut warnings) = match lexer::tokenize_with_warnings(source) {
        Ok(scanned) => scanned,
        Err(error) => return (Err(error), Vec::new()),
    };
    if graphemes && options.columns {
        let error = "columns after a Prepend character in a string at 1:1";
        return (Err(ParseError::Unsupported(error.into())), warnings);
    }
    let tokens = match elixir_tokens::from_tokens(&tokens, source) {
        Ok(tokens) => tokens,
        Err(error) => return (Err(error), warnings),
    };
    // The confusable identifiers end the tokenizer's warnings.
    warnings.extend(elixir_tokens::unicode_lint(&tokens));
    match lalr::parse(tokens, options) {
        Ok((tree, parser_warnings)) => {
            warnings.extend(parser_warnings);
            (Ok(tree), warnings)
        }
        Err(error) => (Err(error), warnings),
    }
}
