//! Maps (`%{k => v, key: v}`), map updates (`%{m | key: v}`) and structs
//! (`%Name{...}`), as Elixir quotes them: `{:%{}, meta, pairs}`, the update
//! as `{:|, meta, [map, pairs]}` inside it, and a struct as
//! `{:%, meta, [name, {:%{}, meta, pairs}]}`.

use super::expr::continues_line;
use super::{Meta, Parser, syntax, unsupported, with_front};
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

    /// A struct's name: Elixir's `map_base_expr`, any term under unary
    /// prefixes with no binary operator and no arguments without parentheses
    /// (`%Foo{}`, `%^name{}`, `%"a"{}`, `%&1{}`, even `%%{}{}`); `...` right
    /// before the braces is nullary.
    fn struct_name(&mut self) -> Result<Term, ParseError> {
        // Spaces may follow `%` (`% Foo{}`, and so `% [] {}` and `% (a) {}`,
        // a list and a parenthesized name); a newline may not, and the lexer
        // rejects `%[` and `%(`, as Elixir's tokenizer does.
        let token = self.peek().clone();
        match token.kind {
            // Elixir's tokenizer drops a newline before an operator that
            // continues a line, so `%\n..{}` is `%..{}`.
            Kind::Separator {
                semicolon: false, ..
            } if matches!(self.peek_at(1).kind, Kind::Operator(operator) if continues_line(operator)) =>
            {
                self.advance();
                return self.struct_name();
            }
            Kind::Separator { .. } | Kind::OpenBrace | Kind::Eof => {
                return unsupported("struct name", &token);
            }
            _ => {}
        }
        let saved = (self.no_call_arguments, self.no_do_block);
        self.no_call_arguments = true;
        self.no_do_block += 1;
        let outer = self.struct_name_nesting.replace(self.nesting);
        let name = self.map_base(true);
        self.struct_name_nesting = outer;
        (self.no_call_arguments, self.no_do_block) = saved;
        name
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
            let newlines = parser.kept_newlines();
            let mut pairs = Vec::new();
            if !parser.at(&Kind::CloseBrace) && !parser.at_keyword() {
                let start = parser.index;
                let first = parser.binary_expression(ABOVE_PIPE)?;
                let before = parser.skip_newlines();
                let pair = if parser.at(&Kind::Operator("|")) {
                    let pipe = parser.advance();
                    // Newlines after `|`, or else those before it.
                    let after = match parser.skip_newlines() {
                        0 => before,
                        after => after,
                    };
                    let mut meta = parser.newlines(after);
                    meta.extend(parser.position(&pipe));
                    if let Some(key) = parser.key_through_pipe(&first, &meta)? {
                        parser.assoc_pair(start, key)?
                    } else {
                        let updates = parser.map_pairs(Vec::new())?;
                        if updates.is_empty() {
                            return syntax("a map update with nothing after `|`", parser.peek());
                        }
                        let update = Term::call(
                            Term::atom("|"),
                            Term::keywords(meta),
                            Term::list(vec![first, Term::list(updates)]),
                        );
                        let close = parser.expect(&Kind::CloseBrace, "`}`")?;
                        return Ok((vec![update], newlines, close));
                    }
                } else {
                    parser.assoc_pair(start, first)?
                };
                pairs.push(pair);
                if parser.comma_at_line_start() {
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

    /// `=> value` after a key read from `start`; with token metadata a call
    /// or variable key records the arrow as `assoc:`.
    /// Without `=>`, the item is the expression alone, as Elixir allows for
    /// macros (`%{unquote_splicing(pairs)}`), if it is a single term: what
    /// `map_base` reads from `start` must end where the key does.
    fn assoc_pair(&mut self, start: usize, key: Term) -> Result<Term, ParseError> {
        // A key may go on through the operators looser than `|` and `=>`
        // (`%{k :: t => v}`); the arrow then marks the outermost of them.
        let key = if self.at_loose_key_operator() {
            self.binary_after(key, 0)?
        } else {
            key
        };
        self.skip_newlines();
        if !self.at(&Kind::Operator("=>")) {
            // Both readings are compared after any newlines that follow.
            let after = self.index;
            self.index = start;
            let saved = (self.no_call_arguments, self.no_do_block);
            self.no_call_arguments = true;
            self.no_do_block += 1;
            let base = self.map_base(false);
            if base.is_ok() {
                self.skip_newlines();
            }
            (self.no_call_arguments, self.no_do_block) = saved;
            let reached = self.index;
            self.index = after;
            base?;
            if reached != after {
                let token = self.tokens[start].clone();
                return syntax(
                    "a map item that is neither a pair nor a single term",
                    &token,
                );
            }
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

    /// Skips newlines after an item, and says whether a comma then starts a
    /// line: a newline may follow a comma, never precede it, including one
    /// the item read already looking for `=>`.
    fn comma_at_line_start(&mut self) -> bool {
        self.skip_newlines();
        self.at(&Kind::Comma)
            && self.index > 0
            && matches!(self.tokens[self.index - 1].kind, Kind::Separator { .. })
    }

    /// Whether an operator looser than `|` follows a map key.
    fn at_loose_key_operator(&self) -> bool {
        matches!(
            self.peek().kind,
            Kind::Operator("::" | "when" | "<-" | "\\\\")
        )
    }

    /// `%{x | a :: t => v}`: a key going on through an operator looser than
    /// `|` takes `x | a` (`|` with `meta`) as its left side, and the map is
    /// no update. `None`, with nothing consumed, for an update.
    fn key_through_pipe(&mut self, first: &Term, meta: &Meta) -> Result<Option<Term>, ParseError> {
        let start = self.index;
        if !self.at_keyword() && !self.at(&Kind::CloseBrace) {
            let key = self.binary_expression(ABOVE_PIPE)?;
            if self.at_loose_key_operator() {
                let left = Term::call(
                    Term::atom("|"),
                    Term::keywords(meta.clone()),
                    Term::list(vec![first.clone(), key]),
                );
                return self.binary_after(left, 0).map(Some);
            }
        }
        self.index = start;
        Ok(None)
    }

    /// Elixir's `map_base_expr`: a term under any unary prefixes, with no
    /// binary operator (`&` only as `&1`). The caller turns off arguments
    /// without parentheses and `do` blocks. `...` takes no operand before
    /// `,` or `}`, nor across a newline (the grammar has no `ellipsis_op
    /// eol`; in a struct's name, only so far when the braces follow), nor,
    /// in a struct's name, before its braces (`%...{}`, `%-...{}`).
    /// `//` is a prefix there too (the grammar's `unary_op_eol -> ternary_op`);
    /// the lexer makes a prefix followed by spaces and `//` a name (`%- // x`).
    fn map_base(&mut self, struct_name: bool) -> Result<Term, ParseError> {
        let token = self.peek().clone();
        match token.kind {
            Kind::Operator("//") => {
                self.advance();
                self.skip_newlines();
                let operand = self.map_base(struct_name)?;
                Ok(self.slash_prefix(&token, operand))
            }
            Kind::Operator(operator @ ("!" | "^" | "not" | "~~~" | "-" | "+" | "...")) => {
                self.advance();
                let nullary = operator == "..."
                    && match self.peek().kind {
                        Kind::Comma | Kind::CloseBrace => true,
                        // In a struct's name, before a newline only when its
                        // braces follow: another token there is an error in
                        // Elixir, not yet reported as one, so it is read as
                        // the operand (and reported unsupported) instead.
                        Kind::Separator { .. } => {
                            !struct_name || self.peek_at(1).kind == Kind::OpenBrace
                        }
                        Kind::OpenBrace => struct_name,
                        _ => false,
                    };
                if nullary {
                    let meta = self.place(&token);
                    return Ok(Term::call(Term::atom("..."), meta, Term::list(Vec::new())));
                }
                // Elixir rejects `... ..` here (`%... ..{}`), at positions not
                // yet modeled.
                if operator == "..." && self.at(&Kind::Operator("..")) {
                    return unsupported("`...` before `..` in a map base", self.peek());
                }
                self.skip_newlines();
                let operand = self.map_base(struct_name)?;
                Ok(Term::call(
                    Term::atom(operator),
                    self.place(&token),
                    Term::list(vec![operand]),
                ))
            }
            Kind::Operator("&") => syntax("a capture other than `&N` as a map item", &token),
            _ => self.unary_expression(),
        }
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
                let start = self.index;
                let key = self.binary_expression(ABOVE_PIPE)?;
                pairs.push(self.assoc_pair(start, key)?);
            }
            if self.comma_at_line_start() {
                return syntax("a comma at the start of a line", self.peek());
            }
            if !self.at(&Kind::Comma) {
                return Ok(pairs);
            }
            self.advance();
        }
    }
}
