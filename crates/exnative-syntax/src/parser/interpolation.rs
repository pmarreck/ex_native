//! Interpolated strings: `{:<<>>, meta, parts}`, where each `#{expr}` becomes
//! `{:"::", m, [{{:., m, [Kernel, :to_string]}, [from_interpolation: true] ++ m,
//! [expr]}, {:binary, m, nil}]}` with the line of its `#`.

use super::{Meta, Parser, block, position, unsupported};
use crate::lexer::{Kind, Part, Token};
use crate::parse::ParseError;
use crate::term::Term;

impl Parser {
    /// With token metadata, an interpolated string records its delimiter,
    /// and a heredoc its indentation too.
    pub fn interpolated(
        &mut self,
        token: &Token,
        parts: Vec<Part>,
        heredoc: Option<usize>,
    ) -> Result<Term, ParseError> {
        let items = self.parts(parts, true)?;
        let mut meta = Vec::new();
        if self.token_metadata() {
            match heredoc {
                Some(indentation) => {
                    meta.push(("delimiter", Term::binary("\"\"\"")));
                    meta.push(("indentation", Term::int(indentation as i64)));
                }
                None => meta.push(("delimiter", Term::binary("\""))),
            }
        }
        meta.extend(self.position(token));
        Ok(Term::call(
            Term::atom("<<>>"),
            Term::keywords(meta),
            Term::list(items),
        ))
    }

    /// `{:sigil_NAME, [delimiter: D] ++ position, [{:<<>>, meta, parts}, modifiers]}`,
    /// with `indentation:` in the `<<>>` metadata of heredoc sigils.
    pub fn sigil(&mut self, token: &Token) -> Result<Term, ParseError> {
        let Kind::Sigil {
            name,
            delimiter,
            parts,
            modifiers,
            indentation,
        } = token.kind.clone()
        else {
            unreachable!()
        };
        let mut contents_meta = Vec::new();
        if let Some(indent) = indentation {
            contents_meta.push(("indentation", Term::int(indent as i64)));
        }
        contents_meta.extend(self.position(token));
        let contents = Term::call(
            Term::atom("<<>>"),
            Term::keywords(contents_meta),
            Term::list(self.parts(parts, true)?),
        );
        let modifiers = Term::list(
            modifiers
                .bytes()
                .map(|byte| Term::int(i64::from(byte)))
                .collect(),
        );
        let mut sigil_meta = vec![("delimiter", Term::Binary(delimiter.into_bytes()))];
        sigil_meta.extend(self.position(token));
        Ok(Term::call(
            Term::Atom(format!("sigil_{name}")),
            Term::keywords(sigil_meta),
            Term::list(vec![contents, modifiers]),
        ))
    }

    /// A quoted atom with interpolation: `:erlang.binary_to_atom(<<parts>>,
    /// :utf8)`, the call recording the delimiter (and `format: :keyword` for
    /// a keyword key) with token metadata.
    pub fn quoted_atom(
        &mut self,
        token: &Token,
        parts: Vec<Part>,
        quote: char,
        keyword: bool,
    ) -> Result<Term, ParseError> {
        let at = self.place(token);
        let binary = Term::call(
            Term::atom("<<>>"),
            at.clone(),
            Term::list(self.parts(parts, true)?),
        );
        let dot = Term::call(
            Term::atom("."),
            at,
            Term::list(vec![Term::atom("erlang"), Term::atom("binary_to_atom")]),
        );
        let mut meta = Vec::new();
        if self.token_metadata() {
            meta.push(("delimiter", Term::binary(&quote.to_string())));
            if keyword {
                meta.push(("format", Term::atom("keyword")));
            }
        }
        meta.extend(self.position(token));
        Ok(Term::call(
            dot,
            Term::keywords(meta),
            Term::list(vec![binary, Term::atom("utf8")]),
        ))
    }

    /// Whether a keyword key is next.
    pub fn at_keyword(&self) -> bool {
        matches!(
            self.peek().kind,
            Kind::KeywordKey(_) | Kind::InterpolatedKey(..)
        )
    }

    /// The keyword key at the current position, consumed, as its term.
    pub fn keyword_key(&mut self) -> Result<Term, ParseError> {
        let token = self.advance();
        match token.kind.clone() {
            Kind::KeywordKey(key) => Ok(Term::Atom(key)),
            Kind::InterpolatedKey(parts, quote) => self.quoted_atom(&token, parts, quote, true),
            _ => unsupported("a keyword key", &token),
        }
    }

    /// An interpolated charlist: `List.to_charlist/1` applied to its parts, with
    /// the delimiter (and a heredoc's indentation) under token metadata.
    pub fn charlist(
        &mut self,
        token: &Token,
        parts: Vec<Part>,
        heredoc: Option<usize>,
    ) -> Result<Term, ParseError> {
        let items = self.parts(parts, false)?;
        let mut meta = Vec::new();
        if self.token_metadata() {
            match heredoc {
                Some(indentation) => {
                    meta.push(("delimiter", Term::binary("'''")));
                    meta.push(("indentation", Term::int(indentation as i64)));
                }
                None => meta.push(("delimiter", Term::binary("'"))),
            }
        }
        meta.extend(self.position(token));
        let dot = Term::call(
            Term::atom("."),
            self.place(token),
            Term::list(vec![Term::atom("Elixir.List"), Term::atom("to_charlist")]),
        );
        Ok(Term::call(
            dot,
            Term::keywords(meta),
            Term::list(vec![Term::list(items)]),
        ))
    }

    /// Text parts as binaries, code parts as `Kernel.to_string/1` calls, in a
    /// binary (`binary`) each typed `::binary`.
    fn parts(&mut self, parts: Vec<Part>, binary: bool) -> Result<Vec<Term>, ParseError> {
        let mut items = Vec::new();
        for part in parts {
            match part {
                Part::Text(text) => items.push(Term::Binary(text.clone())),
                Part::Code {
                    line,
                    column,
                    close_line,
                    close_column,
                    tokens,
                } => {
                    let mut inner = Parser::new(tokens, self.options);
                    let mut expressions = inner.expressions_until(|kind| *kind == Kind::Eof)?;
                    let at = Term::keywords(position(self.options, line, column));
                    // Empty code parses as an empty program, positioned at 1:1;
                    // several expressions form a block without metadata.
                    let expression = match expressions.len() {
                        0 => block(expressions, Term::keywords(position(self.options, 1, 1))),
                        1 => expressions.pop().unwrap(),
                        _ => block(expressions, Term::list(Vec::new())),
                    };
                    let dot = Term::call(
                        Term::atom("."),
                        at.clone(),
                        Term::list(vec![Term::atom("Elixir.Kernel"), Term::atom("to_string")]),
                    );
                    let mut marked: Meta = vec![("from_interpolation", Term::atom("true"))];
                    if self.token_metadata() {
                        marked.push((
                            "closing",
                            Term::keywords(position(self.options, close_line, close_column)),
                        ));
                    }
                    marked.extend(position(self.options, line, column));
                    let to_string =
                        Term::call(dot, Term::keywords(marked), Term::list(vec![expression]));
                    if !binary {
                        items.push(to_string);
                        continue;
                    }
                    let typed = Term::call(Term::atom("binary"), at.clone(), Term::atom("nil"));
                    items.push(Term::call(
                        Term::atom("::"),
                        at,
                        Term::list(vec![to_string, typed]),
                    ));
                }
            }
        }
        Ok(items)
    }
}
