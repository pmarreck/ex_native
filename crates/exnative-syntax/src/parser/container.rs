//! Lists, tuples, parentheses, call arguments and keyword lists. Newlines
//! inside brackets carry no meaning, and a `do` block inside them belongs to
//! the call it follows, not to an enclosing call without parentheses.

use super::{Meta, Parser, block, single_call, syntax, with_front};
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
        let strict = std::mem::replace(&mut self.strict, true);
        let no_call_arguments = std::mem::take(&mut self.no_call_arguments);
        self.nesting += 1;
        let result = f(self);
        self.nesting -= 1;
        self.no_do_block = saved;
        self.strict = strict;
        self.no_call_arguments = no_call_arguments;
        result
    }

    /// Comma-separated items up to `close`, keyword pairs included as
    /// `{key, value}` items.
    pub(super) fn items(&mut self, close: &Kind, what: &str) -> Result<Items, ParseError> {
        self.items_with(close, what, false)
    }

    /// Like `items`; with `sole_call`, a first item may be a call without
    /// parentheses taking several arguments, which then is the only item, as
    /// in `foo(bar 1, 2)` (Elixir accepts a sole such argument in parentheses).
    fn items_with(
        &mut self,
        close: &Kind,
        what: &str,
        sole_call: bool,
    ) -> Result<Items, ParseError> {
        self.bracketed(|parser| {
            let newlines = parser.kept_newlines();
            let mut items = Vec::new();
            let mut plain = None;
            let mut after_comma = false;
            loop {
                parser.skip_newlines();
                if parser.at(close) {
                    // A trailing comma may end a list, tuple, map or keyword
                    // arguments, but not a call's positional arguments.
                    if after_comma && sole_call && plain.is_none() {
                        return syntax("a trailing comma after a call's arguments", parser.peek());
                    }
                    break;
                }
                if parser.at_keyword() {
                    plain.get_or_insert(items.len());
                    let key = parser.keyword_key()?;
                    parser.skip_newlines();
                    let value = parser.expression()?;
                    items.push(Term::tuple(vec![key, value]));
                } else if plain.is_some() {
                    return syntax("an expression after keyword pairs", parser.peek());
                } else {
                    parser.strict = !(sole_call && items.is_empty());
                    let item = parser.expression();
                    parser.strict = true;
                    items.push(item?);
                }
                // A newline may follow a comma, never precede it.
                if parser.skip_newlines() > 0 && parser.at(&Kind::Comma) {
                    return syntax("a comma at the start of a line", parser.peek());
                }
                if !parser.at(&Kind::Comma) {
                    break;
                }
                parser.advance();
                after_comma = true;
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

    /// Arguments in parentheses (`parens`) or another bracket pair, trailing
    /// keyword pairs forming one list argument, and the pair's metadata
    /// (`newlines` and `closing`).
    pub fn call_arguments(
        &mut self,
        close: &Kind,
        what: &str,
        parens: bool,
    ) -> Result<(Vec<Term>, Meta), ParseError> {
        let Items {
            mut items,
            plain,
            newlines,
            close,
        } = self.items_with(close, what, parens)?;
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
            if !self.at_keyword() {
                return syntax("an expression after keyword pairs", self.peek());
            }
            let key = self.keyword_key()?;
            self.skip_newlines();
            // Elixir's grammar lets a keyword value here be a call without
            // parentheses taking several arguments (it warns), even after
            // other arguments.
            let strict = std::mem::replace(&mut self.strict, false);
            let value = self.expression();
            self.strict = strict;
            pairs.push(Term::tuple(vec![key, value?]));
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
        // Keyword pairs need other items before them in a tuple.
        if plain == 0 && !items.is_empty() {
            return syntax("a keyword list inside a tuple", open);
        }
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
        // `(a -> b)`, as in a typespec: the clauses as a plain list, which
        // may start on the next line.
        let newline = matches!(
            self.peek().kind,
            Kind::Separator {
                semicolon: false,
                ..
            }
        );
        if newline && self.clause_ahead_from(1) {
            self.advance();
        }
        if self.clause_ahead() {
            let clauses = self.bracketed(|parser| parser.clauses())?;
            self.expect(&Kind::CloseParen, "`)`")?;
            return Ok(Term::list(clauses));
        }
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
        // `(;)` is an empty block at the `(`, with its `)` as `closing`
        // under token metadata (`()` records `parens:` instead).
        if body.is_empty() && semicolon {
            let mut meta = Vec::new();
            if self.token_metadata() {
                meta.push(("closing", self.place(&close)));
            }
            meta.extend(self.position(open));
            return Ok(Term::call(
                Term::atom("__block__"),
                Term::keywords(meta),
                Term::list(Vec::new()),
            ));
        }
        // `()` is an empty block; with token metadata it records its parentheses.
        if body.is_empty() {
            let mut meta = Vec::new();
            if self.token_metadata() {
                let mut entry = vec![("closing", self.place(&close))];
                entry.extend(self.position(open));
                meta.push(("parens", Term::keywords(entry)));
            }
            return Ok(Term::call(
                Term::atom("__block__"),
                Term::keywords(meta),
                Term::list(Vec::new()),
            ));
        }
        let single_call = single_call(&body);
        if single_call
            && let [Term::Tuple(parts)] = body.as_slice()
            && parts.len() == 3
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
