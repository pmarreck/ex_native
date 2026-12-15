//! `try`: its body, the `rescue` and `catch` clauses that handle what the
//! body raises, `else` on what it returns, and `after`.
//!
//! As Elixir compiles it, the `rescue` clauses come before the `catch`
//! clauses whatever their order in the source; what the `else` clauses or
//! a handler raise is not handled again; an `else` that matches nothing
//! raises `{try_clause, value}`; and `after` runs last, whatever happened,
//! its value dropped, what it raises replacing the result.

use exnative_syntax::term::Term;

use crate::ast::{arrow, atom, head, keyword, list, triple};
use crate::eval::Frame;
use crate::exceptions::{normalize, rescues};
use crate::value::Value;
use crate::{Class, Evaluated, Origin, Stop, error_with, unsupported};

impl Frame<'_> {
    pub(crate) fn try_form(&mut self, options: &Term) -> Evaluated<Value> {
        let Some(body) = keyword(options, "do") else {
            return unsupported("a try without do");
        };
        let result = match self.expr(body) {
            Ok(value) => match keyword(options, "else") {
                Some(clauses) => self.else_clauses(value, clauses),
                None => Ok(value),
            },
            Err(Stop::Raised {
                class,
                reason,
                origin,
            }) => self.handle(class, reason, origin, options),
            Err(stop) => Err(stop),
        };
        match (keyword(options, "after"), &result) {
            (_, Err(Stop::Unsupported(_))) | (None, _) => result,
            (Some(after), _) => {
                self.expr(after)?;
                result
            }
        }
    }

    fn else_clauses(&mut self, value: Value, clauses: &Term) -> Evaluated<Value> {
        for clause in list(clauses).unwrap_or_default() {
            let Some((left, body)) = arrow(clause) else {
                return unsupported("an else clause of another shape");
            };
            let (patterns, guard) = head(left);
            let [pattern] = patterns else {
                return unsupported("an else clause of other than one pattern");
            };
            if self.match_pattern(pattern, &value)? && self.guard(guard)? {
                return self.expr(body);
            }
        }
        error_with("try_clause", value)
    }

    /// The first `rescue` clause, then `catch` clause, that takes what was
    /// raised; with none, it is raised again.
    fn handle(
        &mut self,
        class: Class,
        reason: Value,
        origin: Option<Origin>,
        options: &Term,
    ) -> Evaluated<Value> {
        if class == Class::Error {
            for clause in keyword(options, "rescue")
                .and_then(list)
                .unwrap_or_default()
            {
                if let Some(result) = self.rescue_clause(clause, &reason, origin.as_ref())? {
                    return result;
                }
            }
        }
        for clause in keyword(options, "catch").and_then(list).unwrap_or_default() {
            let Some((left, body)) = arrow(clause) else {
                return unsupported("a catch clause of another shape");
            };
            let (patterns, guard) = head(left);
            // Expansion gives every catch clause its kind, `:throw` where
            // the source leaves it out.
            let [_, _] = patterns else {
                return unsupported("a catch clause of other than two patterns");
            };
            let matched = self.match_all(patterns, &[Value::atom(class.name()), reason.clone()])?;
            if matched && self.guard(guard)? {
                return self.expr(body);
            }
        }
        Err(Stop::Raised {
            class,
            reason,
            origin,
        })
    }

    /// A `rescue` clause: `var`, which takes any error, or `var in
    /// [Exception, ...]` (with `_` for no variable), which takes the
    /// errors those exceptions rescue. The variable is bound to the
    /// exception the error normalizes to. `None` when it does not take
    /// this error.
    fn rescue_clause(
        &mut self,
        clause: &Term,
        reason: &Value,
        origin: Option<&Origin>,
    ) -> Evaluated<Option<Evaluated<Value>>> {
        let Some(([argument], body)) = arrow(clause) else {
            return unsupported("a rescue clause of another shape");
        };
        let variable = match triple(argument) {
            Some((name, _, operands)) if atom(name) == Some("in") => {
                let Some([variable, aliases]) = list(operands) else {
                    return unsupported("a rescue clause of another shape");
                };
                let Some(aliases) = list(aliases) else {
                    return unsupported("a rescue clause whose exceptions are not a list");
                };
                let mut taken = false;
                for alias in aliases {
                    let Term::Atom(alias) = alias else {
                        return unsupported("a rescue clause naming other than modules");
                    };
                    taken |= rescues(alias, reason);
                }
                if !taken {
                    return Ok(None);
                }
                variable
            }
            _ => argument,
        };
        let underscore = matches!(triple(variable), Some((Term::Atom(name), _, context)) if name == "_" && atom(context).is_some());
        if !underscore {
            let exception = normalize(reason, origin)?;
            if !self.match_pattern(variable, &exception)? {
                return unsupported("a rescue clause whose variable does not match");
            }
        }
        Ok(Some(self.expr(body)))
    }
}
