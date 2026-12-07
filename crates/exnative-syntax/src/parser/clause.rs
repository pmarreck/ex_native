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
        let mut depth = 0usize;
        let mut offset = 0;
        loop {
            match &self.peek_at(offset).kind {
                Kind::Operator("->") if depth == 0 => return true,
                Kind::OpenParen | Kind::OpenBracket | Kind::OpenBrace | Kind::Do | Kind::Fn => {
                    depth += 1
                }
                Kind::CloseParen | Kind::CloseBracket | Kind::CloseBrace => {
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
                // So does a line ending with an operator or a comma.
                Kind::Separator {
                    semicolon: false, ..
                } if depth == 0
                    && offset > 0
                    && matches!(
                        self.peek_at(offset - 1).kind,
                        Kind::Operator(_) | Kind::Comma
                    ) => {}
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

    /// Skips separators, keeping a newline that directly precedes `->`.
    pub(super) fn skip_separators_to_arrow(&mut self) {
        while matches!(self.peek().kind, Kind::Separator { .. }) && !self.newline_before_arrow() {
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

    fn clause(&mut self) -> Result<Term, ParseError> {
        // `fn\n -> ...`: a newline before an arrow with no arguments.
        let leading = self.arrow_newlines();
        let (head, parens) = self.clause_head()?;
        // Elixir drops a newline before `->`; the arrow records it unless
        // newlines follow the arrow.
        let before = match self.arrow_newlines() {
            0 => leading,
            before => before,
        };
        let arrow = self.expect(&Kind::Operator("->"), "`->`")?;
        // Newlines directly after the arrow count; after a `;` they do not.
        // A `;` also ends an empty body, which a newline alone does not.
        let (after, semicolon) = match self.peek().kind {
            Kind::Separator {
                eol,
                count,
                semicolon,
                ..
            } => (if eol { count } else { 0 }, semicolon),
            _ => (0, false),
        };
        let after = match after {
            0 => before,
            after => after,
        };
        let mut body = Vec::new();
        loop {
            self.skip_separators();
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
        // `() -> ...` and `() when guard -> ...` have no arguments.
        if self.at(&Kind::OpenParen) && self.peek_at(1).kind == Kind::CloseParen {
            let open = self.advance();
            let close = self.advance();
            let mut parens = Vec::new();
            if self.token_metadata() {
                let mut entry = vec![("closing", self.place(&close))];
                entry.extend(self.position(&open));
                parens.push(("parens", Term::keywords(entry)));
            }
            if self.at(&Kind::Operator("when")) {
                let when = self.advance();
                self.skip_newlines();
                let guard = self.binary_expression(AT_WHEN - 1)?;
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
            if self.at_keyword() {
                return unsupported("keyword arguments in a clause head", self.peek());
            }
            args.push(self.binary_expression(AT_WHEN)?);
            if !self.at(&Kind::Comma) {
                break;
            }
            self.advance();
            self.skip_newlines();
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
            args.push(guard);
            let mut meta = self.newlines(after);
            meta.extend(self.position(&when));
            return Ok((
                vec![Term::call(
                    Term::atom("when"),
                    Term::keywords(meta),
                    Term::list(args),
                )],
                Vec::new(),
            ));
        }
        Ok((args, Vec::new()))
    }

    /// Whether the head is `(args) ->` or `(args) when guard ->` with several
    /// arguments or keyword pairs in the parentheses. A single argument in
    /// parentheses is a parenthesized expression instead.
    fn parenthesized_head(&self) -> bool {
        if !self.at(&Kind::OpenParen) {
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
                Kind::KeywordKey(_) | Kind::InterpolatedKey(_) if depth == 1 && offset == 1 => {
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
            self.skip_newlines();
            args.push(self.binary_expression(AT_WHEN - 1)?);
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
        // A newline directly before `->` belongs to the arrow, not to `fn`.
        let after = match self.newline_before_arrow() {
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
