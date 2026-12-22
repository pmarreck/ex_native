//! Keep Erlang conditionals in guard position. A failed guard (including
//! an exception) selects the next clause. Falling off an if raises if_clause.
use super::{BTreeSet, Mode, Parser, Result, Term, Token};

#[derive(Clone, Copy)]
enum Head {
    Pattern,
    Guard,
    Handler,
}

type Group = (Vec<Term>, Option<(Term, Term)>);

impl Parser<'_> {
    pub(super) fn guard(&mut self) -> Result<Term> {
        let previous = std::mem::replace(&mut self.in_guard, true);
        let result = self.guard_sequences();
        self.in_guard = previous;
        result
    }

    fn guard_sequences(&mut self) -> Result<Term> {
        let mut guard = self.conjunction()?;
        while self.peek().text == ";" {
            let separator = self.take()?;
            // Separate guard sequences must still run if an earlier one raises.
            guard = separator.call("when", vec![guard, self.conjunction()?]);
        }
        Ok(guard)
    }

    fn conjunction(&mut self) -> Result<Term> {
        let mut guard = self.expression(0, Mode::Value)?;
        while self.peek().text == "," {
            let separator = self.take()?;
            guard = separator.call("and", vec![guard, self.expression(0, Mode::Value)?]);
        }
        Ok(guard)
    }

    fn clauses(&mut self, kind: Head) -> Result<Vec<Term>> {
        Ok(self.clause_group(kind, None)?.0)
    }

    // Elixir isolates all clause bindings. Return each binding common
    // to the Erlang clauses alongside the result, then destructure the
    // tuple once in the surrounding context. A branch runs exactly once.
    fn case_expression(&mut self, t: Token<'_>) -> Result<Term> {
        let value = self.expression(0, Mode::Value)?;
        self.require("of")?;
        let (clauses, exports) = self.clause_group(Head::Pattern, Some(t))?;
        let selection = t.call(
            "case",
            vec![value, Term::keywords(vec![("do", Term::list(clauses))])],
        );
        if let Some((tuple, result)) = exports {
            let bind = t.call("=", vec![tuple, selection]);
            Ok(t.call("__block__", vec![bind, result]))
        } else {
            Ok(selection)
        }
    }

    fn clause_group(&mut self, kind: Head, export: Option<Token<'_>>) -> Result<Group> {
        let mut common: Option<BTreeSet<String>> = None;
        let mut clauses = vec![];
        let outer = self.bound.clone();
        loop {
            let start = self.peek();
            let mut head = Vec::new();
            let mut stack = None;
            if matches!(kind, Head::Handler) {
                head.push(self.exception_class()?);
                self.require(":")?;
            }
            if matches!(kind, Head::Guard) {
                head.push(start.call("when", vec![Term::atom("true"), self.guard()?]));
            } else {
                head.push(self.expression(0, Mode::Pattern)?);
                if matches!(kind, Head::Handler) {
                    stack = self.stack_binding()?;
                }
                self.bind();
                if self.eat("when") {
                    head.push(self.guard()?);
                    head = vec![start.call("when", head)];
                }
            }
            let arrow = self.peek();
            self.require("->")?;
            let body = self.sequence()?;
            let body = match stack {
                Some(bind) => start.call("__block__", vec![bind, body]),
                None => body,
            };
            clauses.push((arrow, head, body));
            if export.is_some() {
                match &mut common {
                    None => common = Some(self.bound.difference(&outer).cloned().collect()),
                    Some(names) => names.retain(|name| self.bound.contains(name)),
                }
            }
            self.bound.clone_from(&outer);
            if !self.eat(";") {
                break;
            }
        }
        let exports = if let (Some(start), Some(names)) = (export, common)
            && !names.is_empty()
        {
            let result = Term::call(
                Term::atom("case_result"),
                start.meta(),
                Term::atom("Elixir.ExNative.Erlang"),
            );
            let mut values = vec![result.clone()];
            for name in names {
                values.push(Term::call(
                    Term::atom(&name),
                    start.meta(),
                    Term::atom("nil"),
                ));
                self.bound.insert(name);
            }
            Some((start.call("{}", values), result))
        } else {
            None
        };
        let clauses = clauses
            .into_iter()
            .map(|(arrow, head, body)| {
                let value = if let Some((tuple, result)) = &exports {
                    let bind = arrow.call("=", vec![result.clone(), body]);
                    arrow.call("__block__", vec![bind, tuple.clone()])
                } else {
                    body
                };
                arrow.call("->", vec![Term::list(head), value])
            })
            .collect();
        Ok((clauses, exports))
    }

    pub(super) fn branch(&mut self, t: Token<'_>) -> Result<Term> {
        let result = match t.text {
            "case" => self.case_expression(t)?,
            "receive" => {
                let clauses = if self.peek().text == "after" {
                    t.call("__block__", vec![])
                } else {
                    Term::list(self.clauses(Head::Pattern)?)
                };
                let mut options = vec![("do", clauses)];
                if self.eat("after") {
                    let outer = self.bound.clone();
                    let timeout = self.expression(0, Mode::Value)?;
                    let arrow = self.peek();
                    self.require("->")?;
                    let action = self.sequence()?;
                    self.bound = outer;
                    let after = arrow.call("->", vec![Term::list(vec![timeout]), action]);
                    options.push(("after", Term::list(vec![after])));
                }
                t.call("receive", vec![Term::keywords(options)])
            }
            "if" => {
                let mut clauses = self.clauses(Head::Guard)?;
                let error = t.remote(Term::atom("erlang"), "error", vec![Term::atom("if_clause")]);
                let wildcard = Term::call(Term::atom("_"), t.meta(), Term::atom("nil"));
                clauses.push(t.call("->", vec![Term::list(vec![wildcard]), error]));
                t.call(
                    "case",
                    vec![
                        Term::atom("true"),
                        Term::keywords(vec![("do", Term::list(clauses))]),
                    ],
                )
            }
            "try" => {
                let outer = self.bound.clone();
                let mut args = vec![("do", self.sequence()?)];
                self.bound = outer;
                if self.eat("of") {
                    args.push(("else", Term::list(self.clauses(Head::Pattern)?)));
                }
                self.require("catch")?;
                args.push(("catch", Term::list(self.clauses(Head::Handler)?)));
                t.call("try", vec![Term::keywords(args)])
            }
            _ => return Err(t.error("unsupported Erlang branch")),
        };
        self.require("end")?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use crate::{diff::elixir_like, erlang::module};

    #[test]
    fn only_common_bindings_escape_case_clauses() {
        let tree = module(
            "-module(m). f(N) -> case N of 0 -> R = none; X -> R = {ok,X} end, X = R, R = X.",
        )
        .unwrap();
        let text = elixir_like(&tree.forms);
        assert_eq!(text.matches(":^,").count(), 1);
        assert!(text.contains("case_result"));
        let tree = module("-module(m). f(N) -> case N of 0 -> R = none; X -> X end.").unwrap();
        assert!(!elixir_like(&tree.forms).contains("case_result"));
    }
}

#[cfg(test)]
mod messages {
    use crate::{diff::elixir_like, erlang::module};

    #[test]
    fn receives_match_captured_names_and_send_is_right_associative() {
        let tree = module("-module(m). wait(T) -> P = spawn(fun() -> receive after 0 -> ok end end), P ! self() ! {P,1}, receive {P,X} when X > 0 -> X after T * 2 -> timeout end.").unwrap();
        let text = elixir_like(&tree.forms);
        assert_eq!(text.matches(":^,").count(), 1);
        assert_eq!(text.matches(":receive,").count(), 2);
        assert_eq!(text.matches(":send").count(), 2);
        assert!(module("-module(m). f() -> receive end.").is_err());
        assert!(module("-module(m). f() -> receive after T end.").is_err());
    }
}
