//! Tokens of Elixir source, following the syntax reference in Elixir's
//! documentation. Anything outside the subset written so far is reported as
//! unsupported, so the parser never builds a tree from a misread token.

mod scan;

use crate::parse::ParseError;
use crate::term::Integer;

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// A lowercase or underscore identifier, possibly ending in `?` or `!`.
    Identifier(String),
    /// An identifier written directly before `:` and whitespace: a keyword key.
    KeywordKey(String),
    /// A quoted keyword key with interpolation (`"a#{b}": value`).
    InterpolatedKey(Vec<Part>),
    /// A quoted atom with interpolation (`:"a#{b}"`).
    InterpolatedAtom(Vec<Part>),
    /// An alias segment such as `Foo`.
    Alias(String),
    Atom(String),
    Integer(Integer),
    Float(f64),
    /// A double-quoted string without interpolation.
    String(String),
    /// A string with `#{...}`; a heredoc has the closing delimiter's indentation.
    Interpolated {
        parts: Vec<Part>,
        heredoc: Option<usize>,
    },
    /// A sigil: its name without `~`, opening delimiter, contents, modifier
    /// letters, and the closing delimiter's indentation for heredoc sigils.
    Sigil {
        name: String,
        delimiter: String,
        parts: Vec<Part>,
        modifiers: String,
        indentation: Option<usize>,
    },
    /// An operator, by its spelling.
    Operator(&'static str),
    OpenParen,
    CloseParen,
    OpenBracket,
    CloseBracket,
    OpenBrace,
    CloseBrace,
    Comma,
    /// `<<` and `>>`, which delimit bitstrings.
    OpenBits,
    CloseBits,
    Percent,
    Dot,
    /// `;` or one or more newlines, which end an expression. `newlines` counts
    /// every newline. `count` is the newline count Elixir's metadata reports:
    /// for a separator led by a newline (`eol`), the newlines before any `;`,
    /// counted again from zero after each comment line; for one led by `;`,
    /// the newlines after it. `semicolon` says whether it holds a `;`.
    Separator {
        newlines: usize,
        count: usize,
        eol: bool,
        semicolon: bool,
    },
    Do,
    End,
    Fn,
    True,
    False,
    Nil,
    /// `else`, `rescue`, `catch` and `after`, which start a do-block section.
    BlockKeyword(&'static str),
    Eof,
}

/// A piece of an interpolated string: text, or the tokens of one `#{...}`
/// (ending with `Kind::Eof`) and the line of its `#`.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Text(String),
    /// The tokens of one `#{...}`, with the positions of `#` and `}`.
    Code {
        line: usize,
        column: usize,
        close_line: usize,
        close_column: usize,
        tokens: Vec<Token>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: Kind,
    pub line: usize,
    pub column: usize,
    /// Whether whitespace (not a newline) directly precedes the token.
    pub space_before: bool,
}

/// Splits source into tokens, ending with `Kind::Eof` (for tests).
#[cfg(test)]
pub fn tokenize(source: &str) -> Result<Vec<Token>, ParseError> {
    Ok(tokenize_noting_graphemes(source)?.0)
}

/// The tokens, and whether a string-like literal's columns may depend on
/// grapheme clusters, which this tokenizer does not segment yet.
pub fn tokenize_noting_graphemes(source: &str) -> Result<(Vec<Token>, bool), ParseError> {
    let mut scanner = scan::Scanner::new(source);
    let mut tokens: Vec<Token> = Vec::new();
    loop {
        let token = scanner.next_token()?;
        if std::mem::take(&mut scanner.comment) {
            after_comment(&mut tokens);
        }
        let done = token.kind == Kind::Eof;
        push(&mut tokens, token);
        if done {
            return Ok((tokens, scanner.graphemes));
        }
    }
}

/// Appends a token, merging consecutive separators and counting newlines.
pub(crate) fn push(tokens: &mut Vec<Token>, token: Token) {
    // Newlines around a `.` continue the expression: none after it, and a
    // `.` that starts a line joins the previous one. A `;` still separates.
    let last = tokens.last().map(|token| &token.kind);
    if matches!(
        token.kind,
        Kind::Separator {
            semicolon: false,
            ..
        }
    ) && last == Some(&Kind::Dot)
    {
        return;
    }
    if token.kind == Kind::Dot
        && matches!(
            last,
            Some(Kind::Separator {
                eol: true,
                semicolon: false,
                ..
            })
        )
    {
        tokens.pop();
    }
    if let (
        Kind::Separator {
            newlines,
            semicolon,
            ..
        },
        Some(Token {
            kind:
                Kind::Separator {
                    newlines: total,
                    count,
                    eol,
                    semicolon: seen,
                },
            ..
        }),
    ) = (&token.kind, tokens.last_mut())
    {
        *total += newlines;
        // A newline-led separator stops counting at its first `;`; a
        // `;`-led one counts the newlines after it.
        if !*eol || !*seen {
            *count += newlines;
        }
        *seen |= semicolon;
        return;
    }
    tokens.push(token);
}

/// After a comment line, a newline-led separator before it counts its
/// newlines again from zero.
pub(crate) fn after_comment(tokens: &mut [Token]) {
    if let Some(Token {
        kind:
            Kind::Separator {
                count,
                eol: true,
                semicolon: false,
                ..
            },
        ..
    }) = tokens.last_mut()
    {
        *count = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> Vec<Kind> {
        tokenize(source)
            .unwrap()
            .into_iter()
            .map(|token| token.kind)
            .collect()
    }

    #[test]
    fn tokenizes_a_small_module() {
        assert_eq!(
            kinds("defmodule Hello do\n  def main(), do: IO.puts(\"hi\")\nend\n"),
            vec![
                Kind::Identifier("defmodule".into()),
                Kind::Alias("Hello".into()),
                Kind::Do,
                Kind::Separator {
                    newlines: 1,
                    count: 1,
                    eol: true,
                    semicolon: false
                },
                Kind::Identifier("def".into()),
                Kind::Identifier("main".into()),
                Kind::OpenParen,
                Kind::CloseParen,
                Kind::Comma,
                Kind::KeywordKey("do".into()),
                Kind::Alias("IO".into()),
                Kind::Dot,
                Kind::Identifier("puts".into()),
                Kind::OpenParen,
                Kind::String("hi".into()),
                Kind::CloseParen,
                Kind::Separator {
                    newlines: 1,
                    count: 1,
                    eol: true,
                    semicolon: false
                },
                Kind::End,
                Kind::Separator {
                    newlines: 1,
                    count: 1,
                    eol: true,
                    semicolon: false
                },
                Kind::Eof,
            ]
        );
    }

    #[test]
    fn records_positions_and_spacing() {
        let tokens = tokenize("a  + b").unwrap();
        assert_eq!(
            (tokens[1].line, tokens[1].column, tokens[1].space_before),
            (1, 4, true)
        );
        assert_eq!((tokens[0].column, tokens[0].space_before), (1, false));
    }

    #[test]
    fn reports_unsupported_input() {
        assert!(matches!(
            tokenize("\"\\xFF\""),
            Err(ParseError::Unsupported(_))
        ));
    }

    /// The separator between `a` and `b` in `source`.
    fn separator(source: &str) -> Token {
        tokenize(source)
            .unwrap()
            .into_iter()
            .find(|token| matches!(token.kind, Kind::Separator { .. }))
            .unwrap()
    }

    #[test]
    fn counts_separator_newlines_as_elixir_reports_them() {
        // Newlines after `a`: counted from the first.
        assert_eq!(
            separator("a\n\nb").kind,
            Kind::Separator {
                newlines: 2,
                count: 2,
                eol: true,
                semicolon: false
            }
        );
        // A comment line starts the count again.
        assert_eq!(
            separator("a\n# c\n\nb").kind,
            Kind::Separator {
                newlines: 3,
                count: 2,
                eol: true,
                semicolon: false
            }
        );
        // A `;`-led separator counts the newlines after it.
        assert_eq!(
            separator("a;\n\nb").kind,
            Kind::Separator {
                newlines: 2,
                count: 2,
                eol: false,
                semicolon: true
            }
        );
        assert_eq!(
            separator("a; b").kind,
            Kind::Separator {
                newlines: 0,
                count: 0,
                eol: false,
                semicolon: true
            }
        );
        // A newline-led separator stops counting at its `;`.
        assert_eq!(
            separator("a\n;\nb").kind,
            Kind::Separator {
                newlines: 2,
                count: 1,
                eol: true,
                semicolon: true
            }
        );
    }

    #[test]
    fn positions_the_newline_after_a_comment_at_its_hash() {
        let token = separator("a  # note\nb");
        assert_eq!((token.line, token.column), (1, 4));
        let token = separator("a\nb");
        assert_eq!((token.line, token.column), (1, 2));
    }

    #[test]
    fn notes_strings_whose_columns_may_need_grapheme_clusters() {
        let noted = |source: &str| tokenize_noting_graphemes(source).unwrap().1;
        // Below U+0300 every code point is its own cluster.
        assert!(!noted("f(\"é\")"));
        // From U+0300 up a code point may join a cluster: a later column on
        // the same line could depend on it.
        assert!(noted("f(\"e\u{301}\")"));
        assert!(noted("\"\u{2602} #{x}\""));
        // A heredoc content line moves no recorded column.
        assert!(!noted("\"\"\"\n\u{2602}\n\"\"\"\n"));
        // A comment moves no column at all.
        assert!(!noted("a # e\u{301}\nb"));
    }
}
