//! Maps (`%{k => v, key: v}`), map updates (`%{m | key: v}`) and structs
//! (`%Name{...}`), as Elixir quotes them: `{:%{}, meta, pairs}`, the update
//! as `{:|, meta, [map, pairs]}` inside it, and a struct as
//! `{:%, meta, [name, {:%{}, meta, pairs}]}`.

use super::{Parser, syntax, unsupported, with_front};
use crate::lexer::{Kind, Token};
use crate::parse::ParseError;
use crate::term::Term;

/// Binding power below `|` (4): keys and the updated map stop before it.
const ABOVE_PIPE: u8 = 4;

impl Parser {
    pub fn map_or_struct(&mut self, percent: &Token) -> Result<Term, ParseError> {
        if self.at(&Kind::OpenBrace) && !self.peek().space_before {
            return self.map_literal(Some(percent));
        }
        let name = self.struct_name()?;
        // The braces may follow after spaces or on a later line.
        self.skip_newlines();
        if !self.at(&Kind::OpenBrace) {
            return unsupported("struct without braces", self.peek());
        }
        let map = self.map_literal(None)?;
        Ok(Term::call(
            Term::atom("%"),
            self.place(percent),
            Term::list(vec![name, map]),
        ))
    }

    /// A struct's name: an alias, variable, atom, module attribute or call,
    /// with any `.` access, under any unary prefixes (`%^name{}`), and no
    /// binary operators, as Elixir's `map_base_expr` allows.
    fn struct_name(&mut self) -> Result<Term, ParseError> {
        let token = self.peek().clone();
        if token.space_before {
            return unsupported("struct name", &token);
        }
        match token.kind {
            Kind::Operator(operator @ ("^" | "!" | "+" | "-")) => {
                self.advance();
                let inner = self.struct_name()?;
                Ok(Term::call(
                    Term::atom(operator),
                    self.place(&token),
                    Term::list(vec![inner]),
                ))
            }
            Kind::Operator("@")
            | Kind::Alias(_)
            | Kind::Identifier(_)
            | Kind::Atom(_)
            | Kind::InterpolatedAtom(_) => self.postfix_expression(),
            _ => unsupported("struct name", &token),
        }
    }

    /// `{...}` after `%` or a struct name. `%{` is one token in Elixir, so a
    /// map is positioned at its `%`; a struct's map at its `{`.
    fn map_literal(&mut self, percent: Option<&Token>) -> Result<Term, ParseError> {
        let open = self.advance();
        let at = percent.unwrap_or(&open).clone();
        let (pairs, newlines, close) = self.map_body()?;
        let mut meta = self.pair(newlines, &close);
        meta.extend(self.position(&at));
        Ok(Term::call(
            Term::atom("%{}"),
            Term::keywords(meta),
            Term::list(pairs),
        ))
    }

    /// The pairs between `{` and `}`, or the single update term, with the
    /// newlines after `{` and the closing `}`.
    fn map_body(&mut self) -> Result<(Vec<Term>, usize, Token), ParseError> {
        self.bracketed(|parser| {
            let newlines = parser.skip_newlines();
            let mut pairs = Vec::new();
            if !parser.at(&Kind::CloseBrace) && !parser.at_keyword() {
                let first = parser.binary_expression(ABOVE_PIPE)?;
                let before = parser.skip_newlines();
                if parser.at(&Kind::Operator("|")) {
                    let pipe = parser.advance();
                    // Newlines after `|`, or else those before it.
                    let after = match parser.skip_newlines() {
                        0 => before,
                        after => after,
                    };
                    let updates = parser.map_pairs(Vec::new())?;
                    let mut meta = parser.newlines(after);
                    meta.extend(parser.position(&pipe));
                    let update = Term::call(
                        Term::atom("|"),
                        Term::keywords(meta),
                        Term::list(vec![first, Term::list(updates)]),
                    );
                    let close = parser.expect(&Kind::CloseBrace, "`}`")?;
                    return Ok((vec![update], newlines, close));
                }
                pairs.push(parser.assoc_pair(first)?);
                // A newline may follow a comma, never precede it.
                if parser.skip_newlines() > 0 && parser.at(&Kind::Comma) {
                    return syntax("a comma at the start of a line", parser.peek());
                }
                if parser.at(&Kind::Comma) {
                    parser.advance();
                } else {
                    let close = parser.expect(&Kind::CloseBrace, "`}`")?;
                    return Ok((pairs, newlines, close));
                }
            }
            let pairs = parser.map_pairs(pairs)?;
            let close = parser.expect(&Kind::CloseBrace, "`}`")?;
            Ok((pairs, newlines, close))
        })
    }

    /// `=> value` after a key; with token metadata a call or variable key
    /// records the arrow as `assoc:`.
    /// Without `=>`, the item is the expression alone, as Elixir allows for
    /// macros (`%{unquote_splicing(pairs)}`).
    fn assoc_pair(&mut self, key: Term) -> Result<Term, ParseError> {
        self.skip_newlines();
        if !self.at(&Kind::Operator("=>")) {
            return Ok(key);
        }
        let arrow = self.expect(&Kind::Operator("=>"), "`=>`")?;
        self.skip_newlines();
        let value = self.expression()?;
        let key = if self.token_metadata() {
            with_front(key, "assoc", self.place(&arrow))
        } else {
            key
        };
        Ok(Term::tuple(vec![key, value]))
    }

    /// Comma-separated `key => value` and `key: value` pairs up to `}`,
    /// keyword pairs last.
    fn map_pairs(&mut self, mut pairs: Vec<Term>) -> Result<Vec<Term>, ParseError> {
        let mut keywords = false;
        loop {
            self.skip_newlines();
            if self.at(&Kind::CloseBrace) {
                return Ok(pairs);
            }
            if self.at_keyword() {
                keywords = true;
                let key = self.keyword_key()?;
                self.skip_newlines();
                let value = self.expression()?;
                pairs.push(Term::tuple(vec![key, value]));
            } else if keywords {
                return unsupported("a pair after keyword pairs", self.peek());
            } else {
                let key = self.binary_expression(ABOVE_PIPE)?;
                pairs.push(self.assoc_pair(key)?);
            }
            if self.skip_newlines() > 0 && self.at(&Kind::Comma) {
                return syntax("a comma at the start of a line", self.peek());
            }
            if !self.at(&Kind::Comma) {
                return Ok(pairs);
            }
            self.advance();
        }
    }
}
