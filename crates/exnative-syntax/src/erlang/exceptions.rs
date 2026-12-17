//! An Erlang catch expression returns thrown values directly. Exit and
//! error reasons have different shapes. Only errors carry a stack.
use super::{Mode, Parser, Result, Term, Token};

fn trace(t: Token<'_>) -> Term {
    Term::call(Term::atom("__STACKTRACE__"), t.meta(), Term::atom("nil"))
}

impl Parser<'_> {
    pub(super) fn caught(&mut self, t: Token<'_>) -> Result<Term> {
        let outer = self.bound.clone();
        let body = self.expression(0, Mode::Value)?;
        self.bound = outer;
        let reason = Term::call(
            Term::atom("caught_reason"),
            t.meta(),
            Term::atom("Elixir.ExNative.Erlang"),
        );
        let clause = |class: &str, value: Term| {
            let head = Term::list(vec![Term::atom(class), reason.clone()]);
            t.call("->", vec![head, value])
        };
        let exit = |value| t.call("{}", vec![Term::atom("EXIT"), value]);
        let handlers = vec![
            clause("throw", reason.clone()),
            clause("exit", exit(reason.clone())),
            clause("error", exit(t.call("{}", vec![reason.clone(), trace(t)]))),
        ];
        Ok(t.call(
            "try",
            vec![Term::keywords(vec![
                ("do", body),
                ("catch", Term::list(handlers)),
            ])],
        ))
    }

    pub(super) fn exception_class(&mut self) -> Result<Term> {
        let class = self.peek();
        if class.variable() {
            return self.expression(0, Mode::Pattern);
        }
        let name = self.name()?;
        if !matches!(name.as_str(), "throw" | "error" | "exit") {
            return Err(class.error("expected Erlang catch class"));
        }
        Ok(Term::atom(&name))
    }

    pub(super) fn stack_binding(&mut self) -> Result<Option<Term>> {
        if !self.eat(":") {
            return Ok(None);
        }
        let var = self.take()?;
        if !var.variable() || self.bound.contains(var.text) || self.pending.contains(var.text) {
            return Err(var.error("expected a fresh Erlang stacktrace variable"));
        }
        if var.text == "_" {
            return Ok(None);
        }
        self.pending.insert(var.text.to_owned());
        let binding = Term::call(Term::atom(var.text), var.meta(), Term::atom("nil"));
        Ok(Some(var.call("=", vec![binding, trace(var)])))
    }
}

#[cfg(test)]
mod tests {
    use crate::{diff::elixir_like, erlang::module};

    #[test]
    fn caught_and_reraised_reasons_keep_their_trace() {
        let tree = module("-module(m). f(X) -> catch g(X). g(X) -> try error(X) catch C:R:S -> erlang:raise(C, {wrapped,R}, S) end.").unwrap();
        let text = elixir_like(&tree.forms);
        assert_eq!(text.matches("__STACKTRACE__").count(), 2);
        assert!(text.contains("EXIT"));
        for stack in ["X", "R", "C", "not_a_variable"] {
            let source = format!("-module(m). f(X) -> try error(X) catch C:R:{stack} -> R end.");
            assert!(
                module(&source)
                    .unwrap_err()
                    .contains("fresh Erlang stacktrace")
            );
        }
    }
}
