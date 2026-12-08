//! Elixir's tokenizer's terminators. Each `(`, `[`, `{`, `<<`, `fn` and
//! `do` stays open until its closer, and the tokenizer stops at the first
//! closer that does not close the innermost opener, or at the end of the
//! input with an opener still open, before anything is parsed. The errors
//! sit where Elixir's do: an unmatched closer at itself, a mismatched one at
//! the opener it fails to close, and a missing terminator at the innermost
//! opener. The tokenizer also rejects a `(` right after an alias (`Foo(1)`,
//! `Foo (1)`), a `{` after `%` and a space, and `%(` and `%[` anywhere (a map
//! needs `%{`), at the `%`.

use super::{Kind, Token, messages};
use crate::errors::{Message, SyntaxError};
use crate::parse::ParseError;
use crate::term::Term;

/// The openers not yet closed, innermost last, with their positions and
/// the indentation of their line, and the hints Elixir gathers from
/// indentation, most recent first.
#[derive(Default)]
pub(crate) struct Delimiters {
    open: Vec<(Kind, usize, usize, usize)>,
    hints: Vec<Hint>,
}

/// `mismatch_hints`: an `fn` or `do` that a later one of the same kind,
/// indented no deeper, followed while it was open (it may lack its `end`),
/// or an `end` indented deeper than the `do` it closed (that `do` may be
/// missing).
enum Hint {
    Opener(Kind, usize),
    End(usize),
}

/// Elixir's error at `line`:`column` with its message and token.
fn error<T>(line: usize, column: usize, message: &str, token: &str) -> Result<T, ParseError> {
    Err(ParseError::Syntax(SyntaxError {
        token: token.to_owned(),
        ..SyntaxError::new(line, Some(column), message)
    }))
}

/// `unexpected_token_or_reserved/1`.
fn unexpected(closer: &Kind) -> &'static str {
    match closer {
        Kind::End => messages::UNEXPECTED_RESERVED_WORD,
        _ => messages::UNEXPECTED_TOKEN,
    }
}

fn int(n: usize) -> Term {
    Term::int(n as i64)
}

/// The closer `opener` waits for.
fn closer(opener: &Kind) -> Kind {
    match opener {
        Kind::OpenParen => Kind::CloseParen,
        Kind::OpenBracket => Kind::CloseBracket,
        Kind::OpenBrace => Kind::CloseBrace,
        Kind::OpenBits => Kind::CloseBits,
        _ => Kind::End,
    }
}

fn spelling(kind: &Kind) -> &'static str {
    match kind {
        Kind::OpenParen => "(",
        Kind::CloseParen => ")",
        Kind::OpenBracket => "[",
        Kind::CloseBracket => "]",
        Kind::OpenBrace => "{",
        Kind::CloseBrace => "}",
        Kind::OpenBits => "<<",
        Kind::CloseBits => ">>",
        Kind::Fn => "fn",
        Kind::Do => "do",
        _ => "end",
    }
}

impl Delimiters {
    /// Whether every opener has closed.
    pub(crate) fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    /// Takes `token`, which follows `previous`, into account.
    pub(crate) fn check(
        &mut self,
        token: &Token,
        previous: Option<&Token>,
        indentation: usize,
    ) -> Result<(), ParseError> {
        let after_percent = previous.is_some_and(|previous| previous.kind == Kind::Percent);
        // After a `.`, `fn`, `do` and `end` are names (`foo.do`).
        if previous.is_some_and(|previous| previous.kind == Kind::Dot)
            && matches!(token.kind, Kind::Fn | Kind::Do | Kind::End)
        {
            return Ok(());
        }
        match token.kind {
            Kind::OpenParen
                if previous.is_some_and(|previous| matches!(previous.kind, Kind::Alias(_))) =>
            {
                let Some(Kind::Alias(alias)) = previous.map(|previous| &previous.kind) else {
                    unreachable!("the guard saw an alias")
                };
                error(token.line, token.column, &messages::alias_paren(alias), "(")
            }
            Kind::OpenBrace if after_percent && token.space_before => {
                error(token.line, token.column, messages::MAP_SPACE, "{")
            }
            Kind::OpenParen | Kind::OpenBracket if after_percent && !token.space_before => {
                let percent = previous.expect("a token before");
                let got = format!("%{}", spelling(&token.kind));
                error(percent.line, percent.column, messages::MAP_EXPECTED, &got)
            }
            // `%{` is one token to Elixir, at its `%`.
            Kind::OpenBrace if after_percent => {
                let percent = previous.expect("a token before");
                self.open
                    .push((Kind::OpenBrace, percent.line, percent.column, indentation));
                Ok(())
            }
            Kind::OpenParen
            | Kind::OpenBracket
            | Kind::OpenBrace
            | Kind::OpenBits
            | Kind::Fn
            | Kind::Do => {
                if matches!(token.kind, Kind::Fn | Kind::Do)
                    && let Some((kind, line, _, previous)) = self.open.last()
                    && *kind == token.kind
                    && indentation <= *previous
                {
                    self.hints.insert(0, Hint::Opener(kind.clone(), *line));
                }
                self.open
                    .push((token.kind.clone(), token.line, token.column, indentation));
                Ok(())
            }
            Kind::CloseParen
            | Kind::CloseBracket
            | Kind::CloseBrace
            | Kind::CloseBits
            | Kind::End => {
                let Some((opener, line, column, opened_at)) = self.open.last().cloned() else {
                    // An `end` closing nothing gets a pair, its suffix the
                    // hint Elixir gives from indentation (not yet given).
                    if token.kind == Kind::End {
                        return Err(ParseError::Syntax(SyntaxError {
                            message: Message::Pair(
                                unexpected(&Kind::End).to_owned(),
                                self.end_hint(),
                            ),
                            token: "end".to_owned(),
                            ..SyntaxError::new(token.line, Some(token.column), "")
                        }));
                    }
                    return error(
                        token.line,
                        token.column,
                        unexpected(&token.kind),
                        spelling(&token.kind),
                    );
                };
                let expected = closer(&opener);
                if expected != token.kind {
                    return Err(ParseError::Syntax(SyntaxError {
                        meta: vec![
                            ("line", int(line)),
                            ("column", int(column)),
                            ("end_line", int(token.line)),
                            ("end_column", int(token.column)),
                            ("error_type", Term::atom("mismatched_delimiter")),
                            ("opening_delimiter", Term::atom(spelling(&opener))),
                            ("closing_delimiter", Term::atom(spelling(&token.kind))),
                            ("expected_delimiter", Term::atom(spelling(&expected))),
                        ],
                        message: Message::Text(unexpected(&token.kind).to_owned()),
                        token: spelling(&token.kind).to_owned(),
                    }));
                }
                if opener == Kind::Do && token.kind == Kind::End && indentation > opened_at {
                    self.hints.insert(0, Hint::End(token.line));
                }
                self.open.pop();
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// The hint for an `end` that closes nothing: the latest `end` indented
    /// deeper than its `do`.
    fn end_hint(&self) -> String {
        self.hints
            .iter()
            .find_map(|hint| match hint {
                Hint::End(line) => Some(messages::end_hint(*line)),
                _ => None,
            })
            .unwrap_or_default()
    }

    /// At the end of the input, at `end_line`:`end_column`: Elixir's missing
    /// terminator for the innermost opener left open, with its hint from
    /// indentation.
    pub(crate) fn finish(&self, end_line: usize, end_column: usize) -> Result<(), ParseError> {
        match self.open.last() {
            Some((opener, line, column, _)) => {
                let expected = closer(opener);
                let hint = self.hints.iter().find_map(|hint| match hint {
                    Hint::Opener(kind, line) if kind == opener => Some(messages::opener_hint(
                        spelling(opener),
                        spelling(&expected),
                        *line,
                    )),
                    _ => None,
                });
                Err(ParseError::Syntax(SyntaxError {
                    meta: vec![
                        ("opening_delimiter", Term::atom(spelling(opener))),
                        ("expected_delimiter", Term::atom(spelling(&expected))),
                        ("line", int(*line)),
                        ("column", int(*column)),
                        ("end_line", int(end_line)),
                        ("end_column", int(end_column)),
                    ],
                    message: Message::Text(
                        messages::missing_terminator(spelling(&expected))
                            + &hint.unwrap_or_default(),
                    ),
                    token: String::new(),
                }))
            }
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::parse::ParseError;

    fn error(source: &str) -> Option<String> {
        match crate::lexer::tokenize(source) {
            Err(ParseError::Syntax(error)) => Some(error.to_string()),
            _ => None,
        }
    }

    /// The first line of the error `source` gives, which ends with its
    /// position when the message is one line.
    fn error_head(source: &str) -> Option<String> {
        error(source).map(|text| text.lines().next().unwrap_or_default().to_owned())
    }

    #[test]
    fn places_delimiter_errors_where_elixir_does() {
        let cases = [
            ("a )", "unexpected token: ) at 1:3"),
            ("(]", "unexpected token: ] at 1:1"),
            ("a do )", "unexpected token: ) at 1:3"),
            ("[1, (2", "missing terminator: ) at 1:5"),
            ("%{a: 1", "missing terminator: } at 1:1"),
            ("x.%(1)", "expected %{ to define a map, got: %( at 1:3"),
            ("&%[1]", "expected %{ to define a map, got: %[ at 1:2"),
        ];
        for (source, expected) in cases {
            assert_eq!(error_head(source).as_deref(), Some(expected), "{source}");
        }
        // Messages of several lines, with the position after the token.
        let foo = error("Foo (1)").unwrap();
        assert!(foo.starts_with("unexpected ( after alias Foo. Function names"));
        assert!(foo.ends_with("Unexpected token: ( at 1:5"));
        let space = error("% {}").unwrap();
        assert!(space.starts_with("unexpected space between % and {"));
        assert!(space.ends_with("Syntax error before: { at 1:3"));
        assert_eq!(error("% (a) {}"), None);
        assert_eq!(error(":%(1)"), None);
        assert_eq!(error("fn x -> end"), None);
        assert_eq!(error("f do (1) end"), None);
        assert_eq!(error("Foo\n(1)"), None);
        assert_eq!(error("foo.do"), None);
        assert_eq!(error("foo.\nend"), None);
    }
}
