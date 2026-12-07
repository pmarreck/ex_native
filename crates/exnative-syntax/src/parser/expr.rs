//! Operators and precedence, from the operator reference in Elixir's
//! documentation (highest first): `@`, `.`, unary `+ - ! ^ not`, `**`, `* /`,
//! `+ -`, `++ -- +++ --- .. <>` (right), `^^^`, `in`, the arrow and shift family,
//! comparisons, equality, `&& &&& and`, `|| ||| or`, `=` (right), unary `&`,
//! `=>` (right), `|` (right), `::` (right), `when` (right), `<- \\`.

use super::{Parser, position, syntax, unsupported};
use crate::lexer::Kind;
use crate::parse::ParseError;
use crate::term::Term;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Associativity {
    Left,
    Right,
}

/// Binding power and associativity of a binary operator, or `None` when the
/// operator is not binary or not supported yet.
fn binary(operator: &str) -> Option<(u8, Associativity)> {
    use Associativity::{Left, Right};
    Some(match operator {
        "<-" | "\\\\" => (1, Left),
        "when" => (2, Right),
        "::" => (3, Right),
        "|" => (4, Right),
        "=" => (7, Right),
        "||" | "|||" | "or" => (8, Left),
        "&&" | "&&&" | "and" => (9, Left),
        "==" | "!=" | "=~" | "===" | "!==" => (10, Left),
        "<" | ">" | "<=" | ">=" => (11, Left),
        "|>" | "<<<" | ">>>" | "<<~" | "~>>" | "<~" | "~>" | "<~>" => (12, Left),
        "in" => (13, Left),
        "^^^" => (14, Left),
        "//" => (15, Right),
        "++" | "--" | "+++" | "---" | ".." | "<>" => (16, Right),
        "+" | "-" => (17, Left),
        "*" | "/" => (18, Left),
        "**" => (19, Left),
        _ => return None,
    })
}

/// The binding power of a unary operator's operand.
fn unary(operator: &str) -> Option<u8> {
    match operator {
        "&" => Some(6),
        "+" | "-" | "!" | "^" | "not" | "~~~" => Some(20),
        _ => None,
    }
}

/// Whether a line starting with `operator` continues the previous line: a
/// binary operator that cannot be unary.
pub(super) fn continues_line(operator: &str) -> bool {
    binary(operator).is_some() && unary(operator).is_none()
}

impl Parser {
    pub fn expression(&mut self) -> Result<Term, ParseError> {
        self.binary_expression(0)
    }

    /// Operators that bind tighter than `minimum`, applied to an operand.
    pub fn binary_expression(&mut self, minimum: u8) -> Result<Term, ParseError> {
        let mut left = self.unary_expression()?;
        loop {
            // A binary operator may continue an expression on the next line.
            let mut lookahead = 0;
            let before = self.separator_newlines();
            if matches!(self.peek().kind, Kind::Separator { newlines, .. } if newlines > 0) {
                lookahead = 1;
            }
            let token = self.peek_at(lookahead).clone();
            let Kind::Operator(operator) = token.kind else {
                return Ok(left);
            };
            // `a not in b` quotes as `not(a in b)`, at the binding power of `in`.
            if operator == "not" && self.peek_at(lookahead + 1).kind == Kind::Operator("in") {
                let (power, _) = binary("in").unwrap();
                if power <= minimum {
                    return Ok(left);
                }
                for _ in 0..=lookahead {
                    self.advance();
                }
                let within = self.advance();
                // Newlines after `not in`, or else those before `not`.
                let after = match self.skip_newlines() {
                    0 => before,
                    after => after,
                };
                let right = self.binary_expression(power)?;
                let test = Term::call(
                    Term::atom("in"),
                    self.place(&within),
                    Term::list(vec![left, right]),
                );
                let mut meta = self.newlines(after);
                meta.extend(self.position(&token));
                left = Term::call(
                    Term::atom("not"),
                    Term::keywords(meta),
                    Term::list(vec![test]),
                );
                continue;
            }
            let Some((power, associativity)) = binary(operator) else {
                return Ok(left);
            };
            if power <= minimum {
                return Ok(left);
            }
            // An operator that can be unary starts a new expression on its line
            // (`a\n-b` is two expressions), as Elixir's tokenizer keeps the newline.
            if lookahead == 1 && unary(operator).is_some() {
                return Ok(left);
            }
            for _ in 0..=lookahead {
                self.advance();
            }
            // Newlines after the operator are recorded; without them, those
            // before it (the operator continuing an expression on a new line).
            let after = match self.skip_newlines() {
                0 => before,
                after => after,
            };
            let next = if associativity == Associativity::Right {
                power - 1
            } else {
                power
            };
            // In a typespec, keyword pairs may follow `when` (`when t: term()`).
            let right = if operator == "when" && self.at_keyword() {
                self.keyword_list()?
            } else {
                self.binary_expression(next)?
            };
            // The deprecated `!a in b` and `not a in b` mean `!(a in b)`: an
            // unparenthesized unary `!` or `not` moves outside the `in`.
            if operator == "in"
                && let Term::Tuple(parts) = &left
                && parts.len() == 3
                && (parts[0] == Term::atom("!") || parts[0] == Term::atom("not"))
                && let Term::List { items, tail: None } = &parts[2]
                && items.len() == 1
            {
                let (unary, unary_meta, inner) =
                    (parts[0].clone(), parts[1].clone(), items[0].clone());
                let test = Term::call(
                    Term::atom("in"),
                    self.place(&token),
                    Term::list(vec![inner, right]),
                );
                left = Term::call(unary, unary_meta, Term::list(vec![test]));
                continue;
            }
            // `a..b//c` is one node, `:..//`, with the metadata of `..`; any
            // other left side of `//` is an error.
            if operator == "//" {
                let Term::Tuple(parts) = &left else {
                    return syntax(
                        "the range step operator (//) without a range before it",
                        &token,
                    );
                };
                let range_args = match &parts[2] {
                    Term::List { items, tail: None }
                        if parts[0] == Term::atom("..") && items.len() == 2 =>
                    {
                        items.clone()
                    }
                    _ => {
                        return syntax(
                            "the range step operator (//) without a range before it",
                            &token,
                        );
                    }
                };
                let mut args = range_args;
                args.push(right);
                left = Term::call(Term::atom("..//"), parts[1].clone(), Term::list(args));
                continue;
            }
            let mut meta = self.newlines(after);
            meta.extend(self.position(&token));
            left = Term::call(
                Term::atom(operator),
                Term::keywords(meta),
                Term::list(vec![left, right]),
            );
        }
    }

    fn unary_expression(&mut self) -> Result<Term, ParseError> {
        let token = self.peek().clone();
        if let Kind::Operator(operator) = token.kind {
            if operator == "@" {
                return self.postfix_expression();
            }
            // `..` alone is the full range, `{:.., m, []}`; `...` is nullary
            // too unless an operand follows (as `[pid(), ...]` and `(... -> t)`
            // in typespecs), when it is a prefix at the level of `&`.
            if operator == ".." || operator == "..." {
                self.advance();
                if operator == "..." && starts_operand(&self.peek().kind) {
                    let operand = self.binary_expression(6)?;
                    return Ok(Term::call(
                        Term::atom(operator),
                        self.place(&token),
                        Term::list(vec![operand]),
                    ));
                }
                return Ok(Term::call(
                    Term::atom(operator),
                    self.place(&token),
                    Term::list(Vec::new()),
                ));
            }
            // `//` in operand position is unary at the level of `!`, as in
            // `&//2`, the capture of `/` with arity 2: Elixir builds `/`
            // applied to the name `/` and the operand, the outer `/` one
            // column right. (It is not in `unary`: a line starting with `//`
            // still continues the previous one.)
            if operator == "//" {
                self.advance();
                self.skip_newlines();
                let operand = self.binary_expression(20)?;
                let name = Term::call(Term::atom("/"), self.place(&token), Term::atom("nil"));
                let outer = position(self.options, token.line, token.column + 1);
                return Ok(Term::call(
                    Term::atom("/"),
                    Term::keywords(outer),
                    Term::list(vec![name, operand]),
                ));
            }
            let Some(power) = unary(operator) else {
                return unsupported(&format!("operator {operator} in operand position"), &token);
            };
            self.advance();
            // `&1` is a capture placeholder: one operand, not `&` applied to an expression.
            if operator == "&"
                && let Kind::Integer(index) = self.peek().kind.clone()
                && !self.peek().space_before
            {
                self.advance();
                let index = Term::Integer(index);
                let capture =
                    Term::call(Term::atom("&"), self.place(&token), Term::list(vec![index]));
                // Like any term, `&1` takes `.` and bracket access (`&1.field`).
                return self.postfix(capture);
            }
            // The operand may start the next line (`-\n1`), with no metadata.
            self.skip_newlines();
            let operand = self.binary_expression(power)?;
            return Ok(Term::call(
                Term::atom(operator),
                self.place(&token),
                Term::list(vec![operand]),
            ));
        }
        self.postfix_expression()
    }
}

/// Whether a token of `kind` can begin an operand.
fn starts_operand(kind: &Kind) -> bool {
    match kind {
        Kind::Identifier(_)
        | Kind::Alias(_)
        | Kind::Atom(_)
        | Kind::Integer(_)
        | Kind::Float(_)
        | Kind::String(_)
        | Kind::Interpolated { .. }
        | Kind::Charlist { .. }
        | Kind::InterpolatedAtom(_)
        | Kind::Sigil { .. }
        | Kind::True
        | Kind::False
        | Kind::Nil
        | Kind::OpenBracket
        | Kind::OpenBrace
        | Kind::OpenParen
        | Kind::Percent
        | Kind::OpenBits
        | Kind::Fn => true,
        Kind::Operator(operator) => {
            unary(operator).is_some() || matches!(*operator, "@" | ".." | "...")
        }
        _ => false,
    }
}
