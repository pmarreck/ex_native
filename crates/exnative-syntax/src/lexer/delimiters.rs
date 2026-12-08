//! Elixir's tokenizer's terminators. Each `(`, `[`, `{`, `<<`, `fn` and
//! `do` stays open until its closer, and the tokenizer stops at the first
//! closer that does not close the innermost opener, or at the end of the
//! input with an opener still open, before anything is parsed. The errors
//! sit where Elixir's do: an unmatched closer at itself, a mismatched one at
//! the opener it fails to close, and a missing terminator at the innermost
//! opener. The tokenizer also rejects a `(` right after an alias (`Foo(1)`,
//! `Foo (1)`), a `{` after `%` and a space, and `%(` and `%[` anywhere (a map
//! needs `%{`), at the `%`.

use super::{Kind, Token};
use crate::errors::SyntaxError;
use crate::parse::ParseError;

/// The openers not yet closed, innermost last, with their positions.
#[derive(Default)]
pub(crate) struct Delimiters {
    open: Vec<(Kind, usize, usize)>,
}

fn syntax<T>(what: &str, line: usize, column: usize) -> Result<T, ParseError> {
    Err(ParseError::Syntax(SyntaxError::new(
        line,
        Some(column),
        what,
    )))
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
                syntax("a `(` right after an alias", token.line, token.column)
            }
            Kind::OpenBrace if after_percent && token.space_before => {
                syntax("a space between `%` and `{`", token.line, token.column)
            }
            Kind::OpenParen | Kind::OpenBracket if after_percent && !token.space_before => {
                let percent = previous.expect("a token before");
                let what = format!("`%{}` where a map needs `%{{`", spelling(&token.kind));
                syntax(&what, percent.line, percent.column)
            }
            // `%{` is one token to Elixir, at its `%`.
            Kind::OpenBrace if after_percent => {
                let percent = previous.expect("a token before");
                self.open
                    .push((Kind::OpenBrace, percent.line, percent.column));
                Ok(())
            }
            Kind::OpenParen
            | Kind::OpenBracket
            | Kind::OpenBrace
            | Kind::OpenBits
            | Kind::Fn
            | Kind::Do => {
                self.open
                    .push((token.kind.clone(), token.line, token.column));
                Ok(())
            }
            Kind::CloseParen
            | Kind::CloseBracket
            | Kind::CloseBrace
            | Kind::CloseBits
            | Kind::End => {
                let Some((opener, line, column)) = self.open.last().cloned() else {
                    let what = format!("a `{}` closing nothing", spelling(&token.kind));
                    return syntax(&what, token.line, token.column);
                };
                if closer(&opener) != token.kind {
                    let what = format!(
                        "a `{}` closing `{}`",
                        spelling(&token.kind),
                        spelling(&opener)
                    );
                    return syntax(&what, line, column);
                }
                self.open.pop();
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// At the end of the input: an error for the innermost opener left open.
    pub(crate) fn finish(&self) -> Result<(), ParseError> {
        match self.open.last() {
            Some((opener, line, column)) => {
                let what = format!("a `{}` never closed", spelling(opener));
                syntax(&what, *line, *column)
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

    #[test]
    fn places_delimiter_errors_where_elixir_does() {
        assert_eq!(
            error("a )").as_deref(),
            Some("a `)` closing nothing at 1:3")
        );
        assert_eq!(error("(]").as_deref(), Some("a `]` closing `(` at 1:1"));
        assert_eq!(
            error("a do )").as_deref(),
            Some("a `)` closing `do` at 1:3")
        );
        assert_eq!(
            error("[1, (2").as_deref(),
            Some("a `(` never closed at 1:5")
        );
        assert_eq!(
            error("%{a: 1").as_deref(),
            Some("a `{` never closed at 1:1")
        );
        assert_eq!(
            error("Foo (1)").as_deref(),
            Some("a `(` right after an alias at 1:5")
        );
        assert_eq!(
            error("% {}").as_deref(),
            Some("a space between `%` and `{` at 1:3")
        );
        assert_eq!(
            error("x.%(1)").as_deref(),
            Some("`%(` where a map needs `%{` at 1:3")
        );
        assert_eq!(
            error("&%[1]").as_deref(),
            Some("`%[` where a map needs `%{` at 1:2")
        );
        assert_eq!(error("% (a) {}"), None);
        assert_eq!(error(":%(1)"), None);
        assert_eq!(error("fn x -> end"), None);
        assert_eq!(error("f do (1) end"), None);
        assert_eq!(error("Foo\n(1)"), None);
        assert_eq!(error("foo.do"), None);
        assert_eq!(error("foo.\nend"), None);
    }
}
