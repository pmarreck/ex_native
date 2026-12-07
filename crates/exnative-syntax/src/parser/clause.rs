//! `->` clauses, in `fn` and in do-block sections such as `case ... do`.
//! A clause quotes as `{:->, meta, [args, body]}`; a guard folds every
//! argument into one `when` node: `[{:when, meta, args ++ [guard]}]`.

use super::expr::continues_line;
use super::{Meta, Parser, block, syntax, unsupported};
use crate::lexer::{Kind, Token};
use crate::parse::ParseError;
use crate::term::Term;

/// Binding power at `when` (2): clause arguments stop before it.
const AT_WHEN: u8 = 2;

impl Parser {
    /// Whether the tokens up to the end of this line, outside brackets and
    /// nested `fn` or `do` blocks, contain `->`: a clause head starts here.
    pub fn clause_ahead(&self) -> bool {
        self.clause_ahead_from(0)
    }

    /// Whether the token `at` places ahead leaves its line unfinished: an
    /// operator not named after a `.`, a comma or a keyword key.
    fn ends_unfinished(&self, at: usize, start: usize) -> bool {
        match self.peek_at(at).kind {
            Kind::Operator(_) => at == start || self.peek_at(at - 1).kind != Kind::Dot,
            Kind::Comma | Kind::KeywordKey(_) | Kind::InterpolatedKey(..) => true,
            _ => false,
        }
    }

    /// `clause_ahead` from the token `start` places ahead.
    pub fn clause_ahead_from(&self, start: usize) -> bool {
        let mut depth = 0usize;
        let mut offset = start;
        // The depths of the `%`s whose braces have not begun: a struct's
        // name, which a newline may separate from its braces, may itself be
        // a map or struct (`%%{a: 1}\n{b}`).
        let mut struct_names: Vec<usize> = Vec::new();
        loop {
            match &self.peek_at(offset).kind {
                Kind::Operator("->") if depth == 0 => return true,
                Kind::Percent => struct_names.push(depth),
                Kind::Separator {
                    semicolon: false, ..
                } if depth == 0
                    && struct_names.last() == Some(&0)
                    && self.peek_at(offset + 1).kind == Kind::OpenBrace => {}
                Kind::OpenParen
                | Kind::OpenBracket
                | Kind::OpenBrace
                | Kind::OpenBits
                | Kind::Do
                | Kind::Fn => {
                    if self.peek_at(offset).kind == Kind::OpenBrace
                        && struct_names.last() == Some(&depth)
                    {
                        struct_names.pop();
                    }
                    depth += 1
                }
                Kind::CloseParen | Kind::CloseBracket | Kind::CloseBrace | Kind::CloseBits => {
                    if depth == 0 {
                        return false;
                    }
                    depth -= 1;
                }
                Kind::End => {
                    if depth == 0 {
                        return false;
                    }
                    depth -= 1;
                }
                // A line starting with a binary operator (such as a guard's
                // `when`) or with `->` continues the clause head.
                Kind::Separator {
                    semicolon: false, ..
                } if depth == 0
                    && matches!(self.peek_at(offset + 1).kind, Kind::Operator(operator) if continues_line(operator) || operator == "->") =>
                    {}
                // So does a line ending with an operator (not one named after
                // a `.`, as in `IO.in`), a comma or a keyword key.
                Kind::Separator {
                    semicolon: false, ..
                } if depth == 0 && offset > start && self.ends_unfinished(offset - 1, start) => {}
                // A clause may start after a `;` (`(; -> 1)`).
                Kind::Separator {
                    semicolon: true, ..
                } if offset == start
                    && depth == 0
                    && self.peek_at(offset + 1).kind == Kind::Operator("->") => {}
                Kind::Separator { .. } | Kind::BlockKeyword(_) if depth == 0 => return false,
                Kind::Eof => return false,
                _ => {}
            }
            offset += 1;
        }
    }

    /// Whether a newline directly precedes `->`: Elixir drops it, and the
    /// arrow records its count.
    fn newline_before_arrow(&self) -> bool {
        matches!(
            self.peek().kind,
            Kind::Separator {
                semicolon: false,
                ..
            }
        ) && self.peek_at(1).kind == Kind::Operator("->")
    }

    /// The newlines a clause's leading `->` records from the separator
    /// directly before it: a newline's count (Elixir's tokenizer drops it),
    /// or the newlines after a `;` (`(;\n-> 1)`). `None` when no separator
    /// precedes `->` or the arrow records nothing from it (`(; -> 1)`).
    fn leading_arrow_count(&self) -> Option<usize> {
        let Kind::Separator {
            semicolon,
            after_semicolon,
            ..
        } = self.peek().kind
        else {
            return None;
        };
        if self.peek_at(1).kind != Kind::Operator("->") {
            return None;
        }
        match semicolon {
            false => Some(self.separator_newlines()),
            true if after_semicolon > 0 => Some(after_semicolon),
            true => None,
        }
    }

    /// Skips separators, keeping one whose newlines the `->` directly after
    /// it records.
    pub(super) fn skip_separators_to_arrow(&mut self) {
        while matches!(self.peek().kind, Kind::Separator { .. })
            && self.leading_arrow_count().is_none()
        {
            self.advance();
        }
    }

    /// Consumes a newline that directly precedes `->`, returning its count
    /// (0 when there is none).
    fn arrow_newlines(&mut self) -> usize {
        if !self.newline_before_arrow() {
            return 0;
        }
        let count = self.separator_newlines();
        self.advance();
        count
    }

    /// `y when a, b ->`: a comma ends the guard, which then applies only to
    /// the argument before `when` (`[when(y, a), b]`); more arguments follow,
    /// and a `when` in the last of them takes all the others as its own
    /// arguments, as Elixir unwraps a guard only from the last argument.
    fn arguments_after_guard(
        &mut self,
        mut args: Vec<Term>,
        guard: Term,
        meta: Meta,
    ) -> Result<(Vec<Term>, Meta), ParseError> {
        let last = args.pop().expect("a guard has arguments before it");
        args.push(Term::call(
            Term::atom("when"),
            Term::keywords(meta),
            Term::list(vec![last, guard]),
        ));
        self.strict = true;
        while self.at(&Kind::Comma) {
            self.advance();
            self.skip_newlines();
            if self.at(&Kind::Operator("->")) {
                return syntax("a trailing comma in a clause head", self.peek());
            }
            // Keyword pairs come last, as one list argument.
            if self.at_keyword() {
                args.push(self.keyword_list()?);
                break;
            }
            args.push(self.expression()?);
        }
        if let Some(Term::Tuple(parts)) = args.last()
            && parts.len() == 3
            && parts[0] == Term::atom("when")
            && let Term::List { items, tail: None } = &parts[2]
            && items.len() == 2
        {
            let (meta, pair) = (parts[1].clone(), items.clone());
            args.pop();
            args.extend(pair);
            let head = Term::Tuple(vec![Term::atom("when"), meta, Term::list(args)]);
            return Ok((vec![head], Vec::new()));
        }
        Ok((args, Vec::new()))
    }

    /// Whether an operator looser than `when` (`<-`, `\\`) follows,
    /// perhaps starting the next line (`c\n<- d -> e`).
    fn at_loose_operator(&self) -> bool {
        let loose = |kind: &Kind| matches!(kind, Kind::Operator("<-" | "\\\\"));
        loose(&self.peek().kind)
            || (matches!(self.peek().kind, Kind::Separator { newlines, semicolon: false, .. } if newlines > 0)
                && loose(&self.peek_at(1).kind))
    }

    /// Clauses up to `end` or the next section keyword.
    pub fn clauses(&mut self) -> Result<Vec<Term>, ParseError> {
        let saved = std::mem::take(&mut self.no_do_block);
        let strict = std::mem::replace(&mut self.strict, false);
        let result = self.clause_list();
        self.no_do_block = saved;
        self.strict = strict;
        result
    }

    fn clause_list(&mut self) -> Result<Vec<Term>, ParseError> {
        let mut clauses = Vec::new();
        loop {
            self.skip_separators_to_arrow();
            if matches!(
                self.peek().kind,
                Kind::End | Kind::BlockKeyword(_) | Kind::Eof | Kind::CloseParen
            ) {
                return Ok(clauses);
            }
            if !self.clause_ahead() {
                return unsupported("an expression among clauses", self.peek());
            }
            clauses.push(self.clause()?);
        }
    }

    /// One clause; its head's nesting marks where a `do` block is an error,
    /// which its body (and a clause nested in either) sets apart.
    fn clause(&mut self) -> Result<Term, ParseError> {
        let outer = self.head_nesting;
        let clause = self.clause_at_head();
        self.head_nesting = outer;
        clause
    }

    fn clause_at_head(&mut self) -> Result<Term, ParseError> {
        // `fn\n -> ...`: a newline (or a `;` and newlines) before an arrow
        // with no arguments.
        let leading = match self.leading_arrow_count() {
            Some(count) => {
                self.advance();
                count
            }
            None => 0,
        };
        // The head's first argument may be a call taking several arguments
        // without parentheses (`o a, b ->`); after a comma, arguments are
        // siblings, and such a call is ambiguous.
        let strict = std::mem::replace(&mut self.strict, false);
        self.head_nesting = Some(self.nesting);
        let head = self.clause_head();
        self.head_nesting = None;
        self.strict = strict;
        let (head, parens) = head?;
        // Elixir drops a newline before `->`; the arrow records it unless
        // newlines follow the arrow.
        let before = match self.arrow_newlines() {
            0 => leading,
            before => before,
        };
        let arrow = self.expect(&Kind::Operator("->"), "`->`")?;
        // Newlines directly after the arrow count; after a `;` they do not,
        // nor before a binary operator, where Elixir drops them. A `;` ends
        // an empty body, `nil`, which the expressions after it follow.
        let (after, semicolon) = match self.peek().kind {
            Kind::Separator {
                eol,
                count,
                semicolon,
                ..
            } => {
                let dropped = matches!(self.peek_at(1).kind, Kind::Operator(operator) if continues_line(operator));
                (if eol && !dropped { count } else { 0 }, semicolon)
            }
            _ => (0, false),
        };
        let after = match after {
            0 => before,
            after => after,
        };
        let mut body = Vec::new();
        if semicolon {
            body.push(Term::atom("nil"));
        }
        loop {
            // A separator the next clause's `->` records stays for it.
            self.skip_separators_to_arrow();
            if matches!(
                self.peek().kind,
                Kind::End | Kind::BlockKeyword(_) | Kind::CloseParen
            ) && body.is_empty()
            {
                // `x -> end`: the last clause may have no body, which is nil.
                body.push(Term::atom("nil"));
                break;
            }
            if matches!(
                self.peek().kind,
                Kind::End | Kind::BlockKeyword(_) | Kind::Eof | Kind::CloseParen
            ) {
                break;
            }
            if self.clause_ahead() {
                if body.is_empty() && semicolon {
                    body.push(Term::atom("nil"));
                } else if body.is_empty() {
                    // Elixir reads the next line, a clause head, as the body.
                    return syntax("a clause with no body before another clause", &arrow);
                }
                break;
            }
            let expression = self.expression()?;
            body.push(self.annotate_end_of_expression(expression));
            if !matches!(
                self.peek().kind,
                Kind::Separator { .. }
                    | Kind::End
                    | Kind::BlockKeyword(_)
                    | Kind::Eof
                    | Kind::CloseParen
            ) {
                return unsupported("expected the end of a clause expression", self.peek());
            }
        }
        if body.is_empty() {
            return unsupported("an empty clause body", &arrow);
        }
        let body = block(body, Term::list(Vec::new()));
        let mut meta = parens;
        meta.extend(self.newlines(after));
        meta.extend(self.position(&arrow));
        Ok(Term::call(
            Term::atom("->"),
            Term::keywords(meta),
            Term::list(vec![Term::list(head), body]),
        ))
    }

    /// The arguments before `->`, with a guard folded into one `when` node,
    /// and the clause's `parens:` metadata for an empty head `()`.
    fn clause_head(&mut self) -> Result<(Vec<Term>, Meta), ParseError> {
        // `() -> ...` and `() when guard -> ...` have no arguments, and
        // neither has `(` before newlines and `)` (`(\n) ->`), which Elixir's
        // grammar also reads as empty parentheses; a `;` makes a block.
        let newlines_only = |kind: &Kind| {
            matches!(
                kind,
                Kind::Separator {
                    semicolon: false,
                    ..
                }
            )
        };
        let close_at = match (&self.peek_at(1).kind, &self.peek_at(2).kind) {
            (Kind::CloseParen, _) => Some(1),
            (separator, Kind::CloseParen) if newlines_only(separator) => Some(2),
            _ => None,
        };
        if let (true, Some(close_at)) = (self.at(&Kind::OpenParen), close_at) {
            let open = self.advance();
            if close_at == 2 {
                self.advance();
            }
            let close = self.advance();
            let mut parens = Vec::new();
            if self.token_metadata() {
                let mut entry = vec![("closing", self.place(&close))];
                entry.extend(self.position(&open));
                parens.push(("parens", Term::keywords(entry)));
            }
            if self.at(&Kind::Operator("when")) {
                let when = self.advance();
                let guard = self.parenthesized_head_guard()?;
                let when = Term::call(
                    Term::atom("when"),
                    self.place(&when),
                    Term::list(vec![guard]),
                );
                return Ok((vec![when], parens));
            }
            return Ok((Vec::new(), parens));
        }
        if self.parenthesized_head() {
            return self.parenthesized_clause_head();
        }
        let mut args = Vec::new();
        while !self.at(&Kind::Operator("->")) && !self.at(&Kind::Operator("when")) {
            // Keyword pairs come last, as one list argument (`file: x ->`),
            // and a `when` after one is part of its value.
            if self.at_keyword() {
                args.push(self.keyword_list()?);
                break;
            }
            let arg = self.binary_expression(AT_WHEN)?;
            // `<-` and `\\` bind looser than `when` but still within an
            // argument (`a <- c -> d`).
            let arg = if self.at_loose_operator() {
                self.binary_after(arg, 0)?
            } else {
                arg
            };
            args.push(arg);
            if !self.at(&Kind::Comma) {
                break;
            }
            self.advance();
            self.skip_newlines();
            self.strict = true;
            if self.at(&Kind::Operator("->")) {
                return syntax("a trailing comma in a clause head", self.peek());
            }
        }
        // A guard may start the next line; its `when` records those newlines
        // unless newlines follow it.
        let before = match self.peek().kind {
            Kind::Separator {
                semicolon: false, ..
            } if self.peek_at(1).kind == Kind::Operator("when") => {
                let count = self.separator_newlines();
                self.advance();
                count
            }
            _ => 0,
        };
        if self.at(&Kind::Operator("when")) {
            // A guard needs arguments before it, if only `()`.
            if args.is_empty() {
                return syntax("a guard with no arguments before it", self.peek());
            }
            let when = self.advance();
            let after = match self.skip_newlines() {
                0 => before,
                after => after,
            };
            let guard = self.binary_expression(AT_WHEN - 1)?;
            let mut meta = self.newlines(after);
            meta.extend(self.position(&when));
            if self.at(&Kind::Comma) {
                return self.arguments_after_guard(args, guard, meta);
            }
            args.push(guard);
            let head = Term::call(Term::atom("when"), Term::keywords(meta), Term::list(args));
            // `a when b <- c`: the looser operator takes the guarded head as
            // its left operand, and the whole is the one argument.
            if self.at_loose_operator() {
                let head = self.binary_after(head, 0)?;
                return Ok((vec![head], Vec::new()));
            }
            return Ok((vec![head], Vec::new()));
        }
        Ok((args, Vec::new()))
    }

    /// Whether the head is `(args) ->` or `(args) when guard ->` with several
    /// arguments or keyword pairs in the parentheses. A single argument in
    /// parentheses is a parenthesized expression instead, and so is a call
    /// without parentheses taking the commas' items as its arguments
    /// (`(f a, b) ->` is `f(a, b) ->`, as `foo f a, b` is `foo(f(a, b))`).
    fn parenthesized_head(&self) -> bool {
        if !self.at(&Kind::OpenParen) {
            return false;
        }
        if matches!(self.peek_at(1).kind, Kind::Identifier(_))
            && self.peek_at(2).space_before
            && self.starts_argument_at(2)
        {
            return false;
        }
        let (mut depth, mut offset, mut many) = (0usize, 0, false);
        loop {
            match &self.peek_at(offset).kind {
                Kind::OpenParen
                | Kind::OpenBracket
                | Kind::OpenBrace
                | Kind::OpenBits
                | Kind::Do
                | Kind::Fn => depth += 1,
                Kind::CloseParen if depth == 1 => break,
                Kind::CloseParen
                | Kind::CloseBracket
                | Kind::CloseBrace
                | Kind::CloseBits
                | Kind::End => depth = depth.saturating_sub(1),
                Kind::Comma if depth == 1 => many = true,
                Kind::KeywordKey(_) | Kind::InterpolatedKey(..) if depth == 1 && offset == 1 => {
                    many = true
                }
                Kind::Eof => return false,
                _ => {}
            }
            offset += 1;
        }
        many && matches!(
            &self.peek_at(offset + 1).kind,
            Kind::Operator("->" | "when")
        )
    }

    /// The guard after `() when` or `(a, b) when`: Elixir's grammar reads
    /// it as a whole expression (`empty_paren when_op expr`), so it may hold
    /// a `do` block, which the head outside it may not (`(a) when f do end`
    /// and `a when f do end` are errors).
    fn parenthesized_head_guard(&mut self) -> Result<Term, ParseError> {
        self.skip_newlines();
        let head = self.head_nesting.take();
        let guard = self.binary_expression(AT_WHEN - 1);
        self.head_nesting = head;
        guard
    }

    /// `(args) ->`, with the parentheses recorded as `parens:` on the clause
    /// under token metadata, and a guard folded into one `when`.
    fn parenthesized_clause_head(&mut self) -> Result<(Vec<Term>, Meta), ParseError> {
        let open = self.peek().clone();
        self.advance();
        let (mut args, pair) = self.call_arguments(&Kind::CloseParen, "`)`", false)?;
        let mut parens = Vec::new();
        if self.token_metadata() {
            let mut entry: Meta = pair
                .into_iter()
                .filter(|(key, _)| *key == "closing")
                .collect();
            entry.extend(self.position(&open));
            parens.push(("parens", Term::keywords(entry)));
        }
        if self.at(&Kind::Operator("when")) {
            let when = self.advance();
            args.push(self.parenthesized_head_guard()?);
            return Ok((
                vec![Term::call(
                    Term::atom("when"),
                    self.place(&when),
                    Term::list(args),
                )],
                parens,
            ));
        }
        Ok((args, parens))
    }

    /// `fn clauses end`: with token metadata, the newlines after `fn` and
    /// the `end` as `closing`.
    pub fn anonymous_function(&mut self, keyword: &Token) -> Result<Term, ParseError> {
        // A newline directly before `->` belongs to the arrow, not to `fn`,
        // and one before an operator that continues a line (`fn\n// 0 ->`)
        // Elixir's tokenizer drops.
        let dropped =
            matches!(self.peek_at(1).kind, Kind::Operator(operator) if continues_line(operator));
        let after = match self.newline_before_arrow() || dropped {
            true => 0,
            false => self.separator_newlines(),
        };
        let clauses = self.clauses()?;
        let end = self.expect(&Kind::End, "`end`")?;
        if clauses.is_empty() {
            return unsupported("fn without clauses", keyword);
        }
        let mut meta = self.newlines(after);
        if self.token_metadata() {
            meta.push(("closing", self.place(&end)));
        }
        meta.extend(self.position(keyword));
        Ok(Term::call(
            Term::atom("fn"),
            Term::keywords(meta),
            Term::list(clauses),
        ))
    }
}
