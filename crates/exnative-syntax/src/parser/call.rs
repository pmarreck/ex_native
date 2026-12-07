//! Primary expressions: literals, variables, calls with and without
//! parentheses, aliases, remote calls through `.`, and `do` blocks.

use super::{Meta, Parser, block, single_call, syntax, unsupported, with_front};
use crate::lexer::{Kind, Token};
use crate::parse::ParseError;
use crate::term::Term;

impl Parser {
    pub(super) fn primary(&mut self) -> Result<Term, ParseError> {
        let token = self.advance();
        Ok(match token.kind.clone() {
            Kind::Integer(value) => Term::Integer(value),
            Kind::Float(value) => Term::Float(value),
            Kind::String(text) => Term::Binary(text),
            // A charlist is a list of code points; interpolated, a call.
            Kind::Charlist {
                codes,
                parts,
                heredoc,
            } => {
                if parts.is_empty() {
                    let codes = codes.into_iter().map(|code| Term::int(i64::from(code)));
                    return Ok(Term::list(codes.collect()));
                }
                return self.charlist(&token, parts, heredoc);
            }
            Kind::Atom(name) => Term::Atom(name),
            Kind::True => Term::atom("true"),
            Kind::False => Term::atom("false"),
            Kind::Nil => Term::atom("nil"),
            // With token metadata an alias records its last segment.
            Kind::Alias(segment) => {
                let mut meta = Vec::new();
                if self.token_metadata() {
                    meta.push(("last", self.place(&token)));
                }
                meta.extend(self.position(&token));
                Term::call(
                    Term::atom("__aliases__"),
                    Term::keywords(meta),
                    Term::list(vec![Term::Atom(segment)]),
                )
            }
            Kind::Identifier(ref name) => {
                let callee = Term::Atom(name.clone());
                return self.call_after_name(callee, &token, false);
            }
            Kind::OpenBracket => return self.list(&token),
            Kind::OpenBrace => return self.tuple(&token),
            Kind::OpenParen => return self.parenthesized(&token),
            Kind::Percent => return self.map_or_struct(&token),
            Kind::OpenBits => return self.bitstring(&token),
            Kind::Fn => return self.anonymous_function(&token),
            Kind::Sigil { .. } => return self.sigil(&token),
            Kind::Interpolated { ref parts, heredoc } => {
                return self.interpolated(&token, parts.clone(), heredoc);
            }
            Kind::InterpolatedAtom(ref parts, quote) => {
                return self.quoted_atom(&token, parts.clone(), quote, false);
            }
            // `@name` and `@name value`: the call inside `@`, with any `.`
            // access applying to the attribute as a whole.
            Kind::Operator("@") => {
                // The operand may start the next line, as after any unary
                // operator.
                self.skip_newlines();
                let Kind::Identifier(attribute) = self.peek().kind.clone() else {
                    // `@Alias`, `@{...}`, `@[...]`: `@` applies to the primary
                    // term, which binds tighter than `.` (`@Foo.Bar` is
                    // `(@Foo).Bar`); `@!x` to the unary expression.
                    // `@` binds tighter than `.`: after a capture placeholder
                    // or a nullary range the caller's `.` access applies to
                    // the attribute (`@&1.x` is `(@&1).x`).
                    let bare = if self.at(&Kind::CaptureInt) {
                        Some(self.capture_placeholder()?)
                    } else {
                        let range = self.nullary_range();
                        // A nullary range is no access expression: no `[`.
                        if range.is_some() && self.at(&Kind::OpenBracket) {
                            return syntax("an access after `@` and a nullary range", self.peek());
                        }
                        range
                    };
                    if let Some(operand) = bare {
                        return Ok(Term::call(
                            Term::atom("@"),
                            self.place(&token),
                            Term::list(vec![operand]),
                        ));
                    }
                    // An `@` inside another takes one bracket access of its
                    // own (`@@x [1]` is `@((@x)[1])`), and the rest, like a
                    // `.`, apply to the outer one (`@@x [1] [2]` is
                    // `(@((@x)[1]))[2]`, `@@x.y` is `(@(@x)).y`).
                    if self.at(&Kind::Operator("@")) {
                        let inner = self.primary()?;
                        let inner = self.bracket_once(inner)?;
                        return Ok(Term::call(
                            Term::atom("@"),
                            self.place(&token),
                            Term::list(vec![inner]),
                        ));
                    }
                    let operand = match self.peek().kind {
                        // Nullary ranges too (`@ ..`).
                        Kind::Operator(
                            "!" | "^" | "-" | "+" | "not" | "~~~" | "&" | ".." | "..." | "//",
                        )
                        | Kind::CaptureInt => self.unary_expression()?,
                        _ => self.primary()?,
                    };
                    return Ok(Term::call(
                        Term::atom("@"),
                        self.place(&token),
                        Term::list(vec![operand]),
                    ));
                };
                let name = self.advance();
                let call = self.call_after_name(Term::Atom(attribute), &name, false)?;
                let call = self.rest_after_do_block(call)?;
                Term::call(Term::atom("@"), self.place(&token), Term::list(vec![call]))
            }
            _ => return unsupported("this expression", &token),
        })
    }

    /// What follows a function name: parenthesized arguments, arguments
    /// without parentheses, or nothing (a variable, or a field access after `.`).
    pub(super) fn call_after_name(
        &mut self,
        callee: Term,
        name: &Token,
        remote: bool,
    ) -> Result<Term, ParseError> {
        let next = self.peek().clone();
        let name_meta = self.identifier_meta(name);
        if next.kind == Kind::OpenParen && !next.space_before {
            self.advance();
            let (args, mut meta) = self.call_arguments(&Kind::CloseParen, "`)`", true)?;
            let location: Meta = name_meta
                .iter()
                .filter(|(key, _)| *key == "line" || *key == "column")
                .cloned()
                .collect();
            meta.extend(name_meta);
            let mut call = Term::call(callee, Term::keywords(meta), Term::list(args));
            // `unquote(name)(args)`: a second argument list calls the first
            // call's result, positioned at the name. Spacing does not matter
            // after `)` (`f() (1)` is `f()(1)`); a third list is an error.
            if self.at(&Kind::OpenParen) {
                self.advance();
                let (args, mut meta) = self.call_arguments(&Kind::CloseParen, "`)`", true)?;
                meta.extend(location);
                call = Term::call(call, Term::keywords(meta), Term::list(args));
            }
            return self.attach_do_block(call);
        }
        // Elixir's grammar needs no space before such an argument (`foo"x"` is
        // `foo("x")`, `foo.+1` is `foo.+(1)`, `p{1}` is `p({1})`, `a&b` is
        // `a(&b)`); adjacency means something else for `(`, `[` and binary
        // operators. A struct's name takes no arguments (`%p{}`).
        let adjacent = matches!(
            next.kind,
            Kind::OpenBrace
                | Kind::Percent
                | Kind::OpenBits
                | Kind::KeywordKey(_)
                | Kind::InterpolatedKey(..)
                | Kind::Operator("&" | "^" | "!" | "~~~" | "..." | "@" | "not")
                | Kind::CaptureInt
                | Kind::True
                | Kind::False
                | Kind::Nil
                | Kind::Integer(_)
                | Kind::Float(_)
                | Kind::String(_)
                | Kind::Interpolated { .. }
                | Kind::Charlist { .. }
                | Kind::Sigil { .. }
                | Kind::Atom(_)
                | Kind::InterpolatedAtom(..)
                | Kind::Identifier(_)
                | Kind::Alias(_)
        );
        if (next.space_before || adjacent) && self.starts_argument() && !self.no_call_arguments {
            // `foo -1` (space before the sign, none after) is ambiguous with
            // subtraction; a single such argument marks the call.
            let ambiguous = matches!(next.kind, Kind::Operator("-" | "+"))
                && !self.peek_at(1).space_before
                && !matches!(self.peek_at(1).kind, Kind::Separator { .. } | Kind::Eof);
            self.no_do_block += 1;
            let args = self.no_parens_arguments();
            self.no_do_block -= 1;
            let args = args?;
            self.no_parens_end = self.index;
            // The marker needs a single argument; a `do` block counts as one.
            let do_block = self.do_ahead() && self.no_do_block == 0;
            // Where commas separate siblings, a call without parentheses
            // taking several arguments is ambiguous, and Elixir rejects it;
            // with a `do` block it is a block expression, which is allowed.
            if self.strict && args.len() > 1 && !do_block {
                return syntax(
                    "a call without parentheses taking several arguments here",
                    name,
                );
            }
            let mut call_meta = Vec::new();
            if ambiguous && args.len() == 1 && !do_block && !remote {
                call_meta.push(("ambiguous_op", Term::atom("nil")));
            }
            call_meta.extend(name_meta);
            let call = Term::call(callee, Term::keywords(call_meta), Term::list(args));
            return self.attach_do_block(call);
        }
        // Without arguments or parentheses, `do` must follow on the same
        // line: Elixir's tokenizer marks the name as taking a block only then.
        if self.at(&Kind::Do) && self.no_do_block == 0 {
            let call = Term::call(callee, Term::keywords(name_meta), Term::list(Vec::new()));
            return self.attach_do_block(call);
        }
        if remote {
            let mut meta = vec![("no_parens", Term::atom("true"))];
            meta.extend(name_meta);
            return Ok(Term::call(
                callee,
                Term::keywords(meta),
                Term::list(Vec::new()),
            ));
        }
        Ok(Term::call(
            callee,
            Term::keywords(name_meta),
            Term::atom("nil"),
        ))
    }

    /// A function name's position; with token metadata a quoted remote name
    /// (`Mod."name"`) also records its delimiter.
    fn identifier_meta(&self, name: &Token) -> Meta {
        let mut meta = Vec::new();
        if self.token_metadata() {
            match name.kind {
                Kind::String(_) => meta.push(("delimiter", Term::binary("\""))),
                Kind::Charlist { .. } => meta.push(("delimiter", Term::binary("'"))),
                _ => {}
            }
        }
        meta.extend(self.position(name));
        meta
    }

    /// Whether the next token begins an argument of a call without parentheses.
    fn starts_argument(&self) -> bool {
        self.starts_argument_at(0)
    }

    /// Whether the token `offset` ahead begins an argument of a call without
    /// parentheses.
    pub(super) fn starts_argument_at(&self, offset: usize) -> bool {
        let token = self.peek_at(offset);
        match &token.kind {
            Kind::Identifier(_)
            | Kind::Alias(_)
            | Kind::Atom(_)
            | Kind::Charlist { .. }
            | Kind::Integer(_)
            | Kind::Float(_)
            | Kind::String(_)
            | Kind::Interpolated { .. }
            | Kind::Sigil { .. }
            | Kind::KeywordKey(_)
            | Kind::InterpolatedKey(..)
            | Kind::InterpolatedAtom(..)
            | Kind::True
            | Kind::False
            | Kind::Nil
            | Kind::OpenBracket
            | Kind::OpenBrace
            | Kind::Percent
            | Kind::OpenBits
            | Kind::Fn => true,
            // `foo (x)`: with a space, parentheses start an argument.
            Kind::OpenParen => token.space_before,
            // `foo -1` passes -1; `foo - 1` subtracts.
            Kind::Operator("-" | "+") => {
                let after = self.peek_at(offset + 1);
                !after.space_before && !matches!(after.kind, Kind::Separator { .. } | Kind::Eof)
            }
            // `not in` is one operator, which never starts an argument.
            Kind::Operator("not") => self.peek_at(offset + 1).kind != Kind::Operator("in"),
            // Operators that can only be unary: `assert ^x = y`, `@f &g/1`,
            // and `...`, nullary too (`b ...` is `b(...)`).
            Kind::Operator("!" | "@" | "^" | "&" | "~~~" | "...") | Kind::CaptureInt => true,
            _ => false,
        }
    }

    /// Comma-separated arguments up to the end of the expression, with a
    /// trailing keyword list gathered into one list argument.
    /// The first argument may itself be such a call (`foo bar 1, 2` is
    /// `foo(bar(1, 2))`); later arguments are commas' siblings, so strict.
    fn no_parens_arguments(&mut self) -> Result<Vec<Term>, ParseError> {
        let strict = self.strict;
        let result = self.no_parens_argument_list();
        self.strict = strict;
        result
    }

    fn no_parens_argument_list(&mut self) -> Result<Vec<Term>, ParseError> {
        let mut args = Vec::new();
        loop {
            if self.at_keyword() {
                args.push(self.keyword_list()?);
                return Ok(args);
            }
            args.push(self.expression()?);
            if !self.at(&Kind::Comma) {
                return Ok(args);
            }
            self.advance();
            self.skip_newlines();
            self.strict = true;
        }
    }

    /// Whether `do` follows, perhaps on the next line: Elixir drops a newline
    /// before `do`.
    fn do_ahead(&self) -> bool {
        self.at(&Kind::Do)
            || (matches!(
                self.peek().kind,
                Kind::Separator {
                    semicolon: false,
                    ..
                }
            ) && self.peek_at(1).kind == Kind::Do)
    }

    /// Appends `[do: ..., else: ...]` when a `do` block follows.
    pub(super) fn attach_do_block(&mut self, call: Term) -> Result<Term, ParseError> {
        if !self.do_ahead() || self.no_do_block > 0 {
            return Ok(call);
        }
        // `bar do 1 end -> 2`, or `case ... end` joined to a head by an
        // operator starting the next line: in parentheses it would be fine.
        if self.head_nesting == Some(self.nesting) {
            return syntax("a `do` block in a clause head", self.peek());
        }
        if !self.at(&Kind::Do) {
            self.advance();
        }
        let open = self.advance();
        let mut sections = vec![("do", self.block_body(&open, true)?)];
        while let Kind::BlockKeyword(keyword) = self.peek().kind {
            let section = self.advance();
            sections.push((keyword, self.block_body(&section, false)?));
        }
        let end = self.expect(&Kind::End, "`end`")?;
        self.do_block_end = self.index;
        let Term::Tuple(mut parts) = call else {
            unreachable!()
        };
        let Term::List { items, .. } = &mut parts[2] else {
            unreachable!()
        };
        items.push(Term::keywords(sections));
        let call = Term::Tuple(parts);
        // With token metadata, the call records where `do` and `end` are.
        if !self.token_metadata() {
            return Ok(call);
        }
        let call = with_front(call, "end", self.place(&end));
        Ok(with_front(call, "do", self.place(&open)))
    }

    /// A section's body; only the `do` section's block carries its line.
    fn block_body(&mut self, open: &Token, first: bool) -> Result<Term, ParseError> {
        self.skip_separators_to_arrow();
        if self.clause_ahead() {
            return Ok(Term::list(self.clauses()?));
        }
        let token = self.peek().clone();
        let saved = std::mem::take(&mut self.no_do_block);
        let body = self.expressions_until(|kind| {
            matches!(kind, Kind::End | Kind::BlockKeyword(_) | Kind::Eof)
        });
        self.no_do_block = saved;
        let body = body?;
        // The `do` section's block carries the `do` position, and with token
        // metadata a single call there records it as `parens:`; other sections'
        // blocks carry nothing, and an empty one is an empty block.
        let _ = token;
        if !first {
            return Ok(block(body, Term::list(Vec::new())));
        }
        if self.token_metadata() && single_call(&body) {
            let single = body.into_iter().next().unwrap();
            return Ok(with_front(single, "parens", self.place(open)));
        }
        Ok(block(body, self.place(open)))
    }
}
