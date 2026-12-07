//! `->` clauses, in `fn` and in do-block sections such as `case ... do`.
//! A clause quotes as `{:->, meta, [args, body]}`; a guard folds every
//! argument into one `when` node: `[{:when, meta, args ++ [guard]}]`.

use super::expr::continues_line;
use super::{Meta, Parser, block, unsupported};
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
                // `when`) continues the clause head.
                Kind::Separator {
                    semicolon: false, ..
                } if depth == 0
                    && matches!(self.peek_at(offset + 1).kind, Kind::Operator(operator) if continues_line(operator)) =>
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
            self.skip_separators();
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
        let (head, parens) = self.clause_head()?;
        let arrow = self.expect(&Kind::Operator("->"), "`->`")?;
        let after = self.separator_newlines();
        let mut body = Vec::new();
        loop {
            self.skip_separators();
            if matches!(
                self.peek().kind,
                Kind::End | Kind::BlockKeyword(_) | Kind::Eof | Kind::CloseParen
            ) || self.clause_ahead()
            {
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
        let after = self.separator_newlines();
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
