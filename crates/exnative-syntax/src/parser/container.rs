//! Lists, tuples, parentheses, call arguments and keyword lists. Newlines
//! inside brackets carry no meaning, and a `do` block inside them belongs to
//! the call it follows, not to an enclosing call without parentheses.

use super::{Meta, Parser, block, single_call, unsupported, with_front};
use crate::lexer::{Kind, Token};
use crate::parse::ParseError;
use crate::term::Term;

/// The contents of a bracket pair.
pub struct Items {
    pub items: Vec<Term>,
    /// How many leading items came before the keyword pairs.
    pub plain: usize,
    /// Newlines directly after the opening bracket.
    pub newlines: usize,
    pub close: Token,
}

impl Parser {
    /// Runs `f` with `do` blocks allowed again, as inside brackets.
    pub(super) fn bracketed<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> Result<T, ParseError>,
    ) -> Result<T, ParseError> {
        let saved = std::mem::take(&mut self.no_do_block);
        let result = f(self);
        self.no_do_block = saved;
        result
    }

    /// Comma-separated items up to `close`, keyword pairs included as
    /// `{key, value}` items.
    pub(super) fn items(&mut self, close: &Kind, what: &str) -> Result<Items, ParseError> {
        self.bracketed(|parser| {
            let newlines = parser.skip_newlines();
            let mut items = Vec::new();
            let mut plain = None;
            loop {
                parser.skip_newlines();
                if parser.at(close) {
                    break;
                }
                if let Kind::KeywordKey(key) = parser.peek().kind.clone() {
                    plain.get_or_insert(items.len());
                    parser.advance();
                    parser.skip_newlines();
                    let value = parser.expression()?;
                    items.push(Term::tuple(vec![Term::Atom(key), value]));
                } else if plain.is_some() {
                    return unsupported("an expression after keyword pairs", parser.peek());
                } else {
                    items.push(parser.expression()?);
                }
                parser.skip_newlines();
                if !parser.at(&Kind::Comma) {
                    break;
                }
                parser.advance();
            }
            parser.skip_newlines();
            let close = parser.expect(close, what)?;
            let plain = plain.unwrap_or(items.len());
            Ok(Items {
                items,
                plain,
                newlines,
                close,
            })
        })
    }

    /// Arguments in parentheses, trailing keyword pairs forming one list
    /// argument, and the pair's metadata (`newlines` and `closing`).
    pub fn call_arguments(
        &mut self,
        close: &Kind,
        what: &str,
    ) -> Result<(Vec<Term>, Meta), ParseError> {
        let Items {
            mut items,
            plain,
            newlines,
            close,
        } = self.items(close, what)?;
        if plain < items.len() {
            let pairs = items.split_off(plain);
            items.push(Term::list(pairs));
        }
        Ok((items, self.pair(newlines, &close)))
    }

    /// Keyword pairs up to the end of the expression, as one list.
    pub fn keyword_list(&mut self) -> Result<Term, ParseError> {
        let mut pairs = Vec::new();
        loop {
            let Kind::KeywordKey(key) = self.peek().kind.clone() else {
                return unsupported("an expression after keyword pairs", self.peek());
            };
            self.advance();
            self.skip_newlines();
            let value = self.expression()?;
            pairs.push(Term::tuple(vec![Term::Atom(key), value]));
            if !self.at(&Kind::Comma) {
                return Ok(Term::list(pairs));
            }
            self.advance();
            self.skip_newlines();
        }
    }

    /// A list is a literal: it carries no metadata.
    pub fn list(&mut self, _open: &Token) -> Result<Term, ParseError> {
        Ok(Term::list(self.items(&Kind::CloseBracket, "`]`")?.items))
    }

    /// A two-element tuple is a literal; other sizes quote as `{:{}, meta, items}`.
    pub fn tuple(&mut self, open: &Token) -> Result<Term, ParseError> {
        let Items {
            mut items,
            plain,
            newlines,
            close,
        } = self.items(&Kind::CloseBrace, "`}`")?;
        if plain < items.len() {
            let pairs = items.split_off(plain);
            items.push(Term::list(pairs));
        }
        if items.len() == 2 {
            return Ok(Term::tuple(items));
        }
        let mut meta = self.pair(newlines, &close);
        meta.extend(self.position(open));
        Ok(Term::call(
            Term::atom("{}"),
            Term::keywords(meta),
            Term::list(items),
        ))
    }

    /// Parentheses around expressions. A single unary `not` or `!` keeps them
    /// as a block; with token metadata another single call records them as
    /// `parens:`; several expressions, or none, form a block.
    pub fn parenthesized(&mut self, open: &Token) -> Result<Term, ParseError> {
        let semicolon = matches!(
            self.peek().kind,
            Kind::Separator {
                semicolon: true,
                ..
            }
        );
        let body = self.bracketed(|parser| {
            parser.expressions_until(|kind| matches!(kind, Kind::CloseParen | Kind::Eof))
        })?;
        let close = self.expect(&Kind::CloseParen, "`)`")?;
        // `()` is an empty block without metadata; `(;)` waits for the oracle.
        if body.is_empty() && semicolon {
            return unsupported("parentheses holding only `;`", open);
        }
        if body.is_empty() {
            return Ok(Term::call(
                Term::atom("__block__"),
                Term::list(Vec::new()),
                Term::list(Vec::new()),
            ));
        }
        let single_call = single_call(&body);
        if single_call
            && let [Term::Tuple(parts)] = body.as_slice()
            && (parts[0] == Term::atom("not") || parts[0] == Term::atom("!"))
            && matches!(&parts[2], Term::List { items, tail: None } if items.len() == 1)
        {
            return Ok(Term::call(
                Term::atom("__block__"),
                Term::list(Vec::new()),
                Term::list(body),
            ));
        }
        let mut meta = Vec::new();
        if self.token_metadata() {
            meta.push(("closing", self.place(&close)));
        }
        meta.extend(self.position(open));
        if single_call && self.token_metadata() {
            let single = body.into_iter().next().unwrap();
            return Ok(with_front(single, "parens", Term::keywords(meta)));
        }
        Ok(block(body, Term::keywords(meta)))
    }
}
