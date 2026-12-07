//! Operators and precedence, from the operator reference in Elixir's
//! documentation (highest first): `@`, `.`, unary `+ - ! ^ not`, `**`, `* /`,
//! `+ -`, `++ -- +++ --- .. <>` (right), `^^^`, `in`, the arrow and shift family,
//! comparisons, equality, `&& &&& and`, `|| ||| or`, `=` (right), unary `&`,
//! `=>` (right), `|` (right), `::` (right), `when` (right), `<- \\`.

use super::{Parser, position, syntax, unsupported};
use crate::lexer::{Kind, Token};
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
        "|>" | "<<<" | ">>>" | "<<~" | "~>>" | "<~" | "~>" | "<~>" | "<|>" => (12, Left),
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
        let left = self.unary_expression()?;
        self.binary_after(left, minimum)
    }

    /// Operators that bind tighter than `minimum` after the operand `left`.
    pub(super) fn binary_after(&mut self, mut left: Term, minimum: u8) -> Result<Term, ParseError> {
        loop {
            // A binary operator may continue an expression on the next line.
            let mut lookahead = 0;
            let before = self.separator_newlines();
            // Only newlines join: after a `;` an operator starts nothing.
            if matches!(self.peek().kind, Kind::Separator { newlines, semicolon: false, .. } if newlines > 0)
            {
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
                let after = match self.kept_newlines() {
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
            let after = match self.kept_newlines() {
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
                // Not where commas separate siblings (`[x when a: 1]`,
                // `g y, x when a: 1`), whose commas the pairs would take.
                if self.strict {
                    return syntax("keyword pairs after `when` among siblings", self.peek());
                }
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
                // A 2-tuple literal (`{a, b} // c`) is a tuple too: match the
                // whole shape of a call.
                let (meta, mut args) = match &left {
                    Term::Tuple(parts) => match parts.as_slice() {
                        [name, meta, Term::List { items, tail: None }]
                            if *name == Term::atom("..") && items.len() == 2 =>
                        {
                            (meta.clone(), items.clone())
                        }
                        _ => {
                            return syntax(
                                "the range step operator (//) without a range before it",
                                &token,
                            );
                        }
                    },
                    _ => {
                        return syntax(
                            "the range step operator (//) without a range before it",
                            &token,
                        );
                    }
                };
                args.push(right);
                left = Term::call(Term::atom("..//"), meta, Term::list(args));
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

    /// `//` applied as a prefix at `token` to `operand`: `/` applied to the
    /// name `/` and the operand, the outer `/` one column right.
    pub(super) fn slash_prefix(&self, token: &Token, operand: Term) -> Term {
        let name = Term::call(Term::atom("/"), self.place(token), Term::atom("nil"));
        let outer = position(self.options, token.line, token.column + 1);
        Term::call(
            Term::atom("/"),
            Term::keywords(outer),
            Term::list(vec![name, operand]),
        )
    }

    pub(super) fn unary_expression(&mut self) -> Result<Term, ParseError> {
        let token = self.peek().clone();
        // `&1` is a capture placeholder: one integer, not `&` applied to an
        // expression, and like any term it takes `.` and bracket access.
        if token.kind == Kind::CaptureInt {
            let capture = self.capture_placeholder()?;
            return self.postfix(capture);
        }
        if let Kind::Operator(operator) = token.kind {
            if operator == "@" {
                return self.postfix_expression();
            }
            // `..` alone is the full range, `{:.., m, []}`; `...` is nullary
            // too unless an operand follows (as `[pid(), ...]` and `(... -> t)`
            // in typespecs), when it is a prefix at the level of `&`.
            if operator == ".." || operator == "..." {
                if let Some(nullary) = self.nullary_range() {
                    // Nullary, `..` and `...` take `.` access (`....b` is
                    // `(...).b`).
                    if self.at(&Kind::Dot) {
                        return self.postfix(nullary);
                    }
                    return Ok(nullary);
                }
                // `...` with an operand, which may be a `//` starting the
                // next line.
                self.advance();
                if matches!(self.peek().kind, Kind::Separator { .. }) {
                    self.advance();
                }
                let operand = self.binary_expression(6)?;
                let operand = self.rest_after_do_block(operand)?;
                return Ok(Term::call(
                    Term::atom(operator),
                    self.place(&token),
                    Term::list(vec![operand]),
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
                let operand = self.rest_after_do_block(operand)?;
                return Ok(self.slash_prefix(&token, operand));
            }
            let Some(power) = unary(operator) else {
                return unsupported(&format!("operator {operator} in operand position"), &token);
            };
            self.advance();
            // The operand may start the next line (`-\n1`), with no metadata.
            self.skip_newlines();
            let operand = self.binary_expression(power)?;
            let operand = self.rest_after_do_block(operand)?;
            return Ok(Term::call(
                Term::atom(operator),
                self.place(&token),
                Term::list(vec![operand]),
            ));
        }
        self.postfix_expression()
    }
}

impl Parser {
    /// A prefix operator's operand that ends in a `do` block, with the whole
    /// expression after it: Elixir's grammar gives the operator an
    /// expression there (`unmatched_expr -> unary_op_eol expr`), so
    /// `-f do end + 1` is `-(f do end + 1)` and `-f do end = x` is
    /// `-(f do end = x)`. Any other operand is returned as it is.
    pub(super) fn rest_after_do_block(&mut self, operand: Term) -> Result<Term, ParseError> {
        if self.index == self.do_block_end {
            return self.binary_after(operand, 0);
        }
        Ok(operand)
    }

    /// The capture placeholder (`&1`) at the current `capture_int`, with no
    /// access after it.
    pub(super) fn capture_placeholder(&mut self) -> Result<Term, ParseError> {
        let token = self.advance();
        let Kind::Integer(index) = self.peek().kind.clone() else {
            return syntax("a capture placeholder that is not an integer", self.peek());
        };
        self.advance();
        Ok(Term::call(
            Term::atom("&"),
            self.place(&token),
            Term::list(vec![Term::Integer(index)]),
        ))
    }

    /// The nullary range at the current token, consumed: `..` always (`{:..,
    /// m, []}`), `...` unless an operand follows (`[pid(), ...]`). `None`,
    /// consuming nothing, otherwise.
    pub(super) fn nullary_range(&mut self) -> Option<Term> {
        let token = self.peek().clone();
        let Kind::Operator(operator @ (".." | "...")) = token.kind else {
            return None;
        };
        if operator == "..." && self.ellipsis_operand_follows() {
            return None;
        }
        self.advance();
        Some(Term::call(
            Term::atom(operator),
            self.place(&token),
            Term::list(Vec::new()),
        ))
    }

    /// Whether an operand follows the `...` at the current token: a term on
    /// its line, though not `..` (`.....b` makes `...` that range's left
    /// side), or a `//` starting the next line (Elixir's tokenizer drops the
    /// newline, and only a `/` on the same line makes `...` a name).
    fn ellipsis_operand_follows(&self) -> bool {
        let next = &self.peek_at(1).kind;
        let next_line_slash = matches!(
            next,
            Kind::Separator {
                semicolon: false,
                ..
            }
        ) && self.peek_at(2).kind == Kind::Operator("//");
        // `not in` is one binary operator to Elixir's tokenizer: `...` is its
        // left side (`... not in a`).
        let not_in = *next == Kind::Operator("not") && self.peek_at(2).kind == Kind::Operator("in");
        // In a struct's name, the braces are the struct's.
        let struct_braces =
            *next == Kind::OpenBrace && self.struct_name_nesting == Some(self.nesting);
        next_line_slash
            || (starts_operand(next) && *next != Kind::Operator("..") && !not_in && !struct_braces)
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
        | Kind::InterpolatedAtom(..)
        | Kind::Sigil { .. }
        | Kind::True
        | Kind::False
        | Kind::Nil
        | Kind::OpenBracket
        | Kind::OpenBrace
        | Kind::OpenParen
        | Kind::Percent
        | Kind::OpenBits
        | Kind::CaptureInt
        | Kind::Fn => true,
        Kind::Operator(operator) => {
            unary(operator).is_some() || matches!(*operator, "@" | ".." | "...")
        }
        _ => false,
    }
}
