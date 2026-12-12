//! The entry point matching `Code.string_to_quoted/2`: the tokenizer, then
//! the parser on the tables generated from Elixir's grammar (decision 0013).

use crate::errors::SyntaxError;
use crate::term::Term;
use crate::warnings::Warning;
use crate::{elixir_tokens, lalr, lexer};

/// The Unicode version of the grapheme rules, which follow pinned OTP.
pub const UNICODE_VERSION: &str = lexer::UNICODE_VERSION;

/// The Unicode version of the identifier rules, which follow pinned Elixir.
pub const IDENTIFIER_UNICODE_VERSION: &str = lexer::IDENTIFIER_UNICODE_VERSION;

/// The Unicode version of the normalization data, which is pinned OTP's.
pub const NFC_UNICODE_VERSION: &str = lexer::NFC_UNICODE_VERSION;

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
    Syntax(SyntaxError),
}

/// Parses Elixir source into quoted expressions.
pub fn string_to_quoted(source: &str, file: &str, options: Options) -> Result<Term, ParseError> {
    string_to_quoted_with_warnings(source, file, options).0
}

/// The grammar's rules, in the order of `reductions`' counts, each named by
/// its production (src/lalr/tables.rs gives each production's text). The
/// first, the accepting rule, is never reduced by.
pub fn grammar_rules() -> Vec<String> {
    lalr::rules()
}

/// What parsing some source reduced by, and how it ended.
#[derive(Debug)]
pub struct Reductions {
    /// How many times the parse reduced by each of the grammar's rules, in
    /// the order of `grammar_rules`. A rejected parse's counts include the
    /// rule whose action rejected it; source the tokenizer rejects reduces
    /// by none.
    pub counts: Vec<u32>,
    /// The error, when the source is rejected or not handled.
    pub result: Result<(), ParseError>,
}

/// How many times parsing `source` reduced by each of the grammar's rules
/// (`grammar_rules`), and whether it parses: for measuring which
/// productions the inputs Elixir accepts reach, and which the inputs it
/// rejects reach on the way to its error. The options change no reduction.
pub fn reductions(source: &str, options: Options) -> Reductions {
    let none = || vec![0; grammar_rules().len()];
    let tokens = lexer::tokenize_with_warnings(source)
        .and_then(|(tokens, _)| elixir_tokens::from_tokens(&tokens, source));
    let (counts, result) = match tokens {
        Ok(tokens) => lalr::reductions(tokens, options),
        Err(error) => (none(), Err(error)),
    };
    Reductions { counts, result }
}

/// Parses Elixir source into quoted expressions, with the warnings
/// `Code.string_to_quoted/2` would emit, in its order: the tokenizer's
/// whenever tokenizing succeeds, then the parser's when parsing succeeds
/// (src/warnings.rs), which every comparison requires to be Elixir's.
pub fn string_to_quoted_with_warnings(
    source: &str,
    _file: &str,
    options: Options,
) -> (Result<Term, ParseError>, Vec<Warning>) {
    let (tokens, mut warnings) = match lexer::tokenize_with_warnings(source) {
        Ok(scanned) => scanned,
        Err(error) => return (Err(error), Vec::new()),
    };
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

#[cfg(test)]
mod tests {
    use super::{Options, ParseError, grammar_rules, reductions};
    use std::collections::BTreeSet;

    fn count(counts: &[u32], production: &str) -> u32 {
        let rules = grammar_rules();
        let rule = rules.iter().position(|name| name == production).unwrap();
        counts[rule]
    }

    #[test]
    fn names_every_rule_once_with_the_accepting_rule_first() {
        let rules = grammar_rules();
        assert_eq!(rules[0], "Accept");
        assert_eq!(rules.iter().collect::<BTreeSet<_>>().len(), rules.len());
    }

    #[test]
    fn counts_the_rules_a_parse_reduces_by() {
        let parsed = reductions("1 + 2", Options::default());
        assert_eq!(parsed.result, Ok(()));
        let bare = parsed.counts;
        assert_eq!(bare.len(), grammar_rules().len());
        assert_eq!(
            bare[0], 0,
            "the parser accepts rather than reducing by Accept"
        );
        // `grammar -> expr_list`, and with a final newline
        // `grammar -> expr_list eoe`.
        assert_eq!((count(&bare, "Grammar2"), count(&bare, "Grammar4")), (1, 0));
        let ended = reductions("1 + 2\n", Options::default()).counts;
        assert_eq!(
            (count(&ended, "Grammar2"), count(&ended, "Grammar4")),
            (0, 1)
        );
        let detailed = Options {
            columns: true,
            token_metadata: true,
        };
        assert_eq!(reductions("1 + 2", detailed).counts, bare);
    }

    #[test]
    fn counts_a_rejected_parse_up_to_the_rule_that_rejects_it() {
        // `bracket_arg -> open_bracket container_expr , container_args
        // close_bracket` is reduced, and its action reports the error.
        let rejected = reductions("a[1, 2]", Options::default());
        assert!(matches!(rejected.result, Err(ParseError::Syntax(_))));
        assert_eq!(count(&rejected.counts, "BracketArg4"), 1);
        assert_eq!(count(&rejected.counts, "Grammar2"), 0);
        // An error the parser reports at a token reduces only up to it.
        let unfinished = reductions("1 +", Options::default());
        assert!(matches!(unfinished.result, Err(ParseError::Syntax(_))));
        assert_eq!(count(&unfinished.counts, "Grammar2"), 0);
    }

    #[test]
    fn a_cursor_variable_after_keywords_is_the_keyword_error() {
        // Elixir lets keywords be followed only by the call `__cursor__()`
        // (`maybe_bad_keyword_*_follow_up/3` match its empty argument
        // list); the variable `__cursor__`, whose arguments are nil, is the
        // error at the comma, as any other expression would be. The parser
        // panicked on it (mutation seed lines 231).
        for (source, column) in [
            ("foo a: 1, __cursor__", 9),
            ("f(a: 1, __cursor__)", 7),
            ("[a: 1, __cursor__]", 6),
        ] {
            let options = Options {
                columns: true,
                token_metadata: false,
            };
            let Err(ParseError::Syntax(error)) = super::string_to_quoted(source, "nofile", options)
            else {
                panic!("{source} must be a syntax error");
            };
            assert_eq!(error.token, "','", "{source}");
            let at: Vec<_> = error.meta.iter().map(|(key, _)| *key).collect();
            assert_eq!(at, ["line", "column"], "{source}");
            assert_eq!(
                error.meta[1].1,
                crate::term::Term::Integer(column.into()),
                "{source}"
            );
        }
    }

    #[test]
    fn counts_nothing_for_source_the_tokenizer_rejects() {
        let unterminated = reductions("\"abc", Options::default());
        assert!(matches!(unterminated.result, Err(ParseError::Syntax(_))));
        assert_eq!(unterminated.counts.len(), grammar_rules().len());
        assert!(unterminated.counts.iter().all(|&count| count == 0));
    }
}
