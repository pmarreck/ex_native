//! `with`, as expansion leaves it: its clauses, then `[do: body]` or
//! `[do: body, else: clauses]`. Each `pattern <- expression` clause
//! evaluates its expression and matches it, guard included; a bare
//! expression evaluates in its place. When every clause matches, `do`
//! runs. The first value that does not match goes to the `else` clauses,
//! whose first match runs, or with none matching raises
//! `{else_clause, value}`, as Erlang catches it; without `else`, the value
//! is the result.

use exnative_syntax::term::Term;

use crate::ast::{arrow, atom, head, keyword, list, triple};
use crate::eval::Frame;
use crate::value::Value;
use crate::{Evaluated, error_with, unsupported};

impl Frame<'_> {
    /// `with` of `args`, its clauses followed by its options.
    pub(crate) fn with_form(&mut self, args: &[Term]) -> Evaluated<Value> {
        let Some((options, clauses)) = args.split_last() else {
            return unsupported("a with without options");
        };
        let Some(keys) = list(options) else {
            return unsupported("a with whose options are not a list");
        };
        let known = |item: &Term| match item {
            Term::Tuple(pair) if pair.len() == 2 => {
                matches!(atom(&pair[0]), Some("do" | "else"))
            }
            _ => false,
        };
        if !keys.iter().all(known) {
            return unsupported("a with of options other than do and else");
        }
        let Some(body) = keyword(options, "do") else {
            return unsupported("a with without do");
        };
        let otherwise = keyword(options, "else");
        for clause in clauses {
            let Some((name, _, parts)) = triple(clause) else {
                self.expr(clause)?;
                continue;
            };
            if atom(name) != Some("<-") {
                self.expr(clause)?;
                continue;
            }
            let Some([left, right]) = list(parts) else {
                return unsupported("a with clause of another shape");
            };
            let value = self.expr(right)?;
            let (patterns, guard) = head(std::slice::from_ref(left));
            let [pattern] = patterns else {
                return unsupported("a with clause of other than one pattern");
            };
            if !(self.match_pattern(pattern, &value)? && self.guard(guard)?) {
                return match otherwise {
                    None => Ok(value),
                    Some(clauses) => self.with_else(clauses, value),
                };
            }
        }
        self.expr(body)
    }

    /// The `else` clauses of a `with` on the value that did not match.
    fn with_else(&mut self, clauses: &Term, value: Value) -> Evaluated<Value> {
        let Some(clauses) = list(clauses) else {
            return unsupported("with's else clauses of another shape");
        };
        for clause in clauses {
            let Some((left, body)) = arrow(clause) else {
                return unsupported("a with's else clause of another shape");
            };
            let (patterns, guard) = head(left);
            let [pattern] = patterns else {
                return unsupported("a with's else clause of other than one pattern");
            };
            if self.match_pattern(pattern, &value)? && self.guard(guard)? {
                return self.expr(body);
            }
        }
        error_with("else_clause", value)
    }
}
