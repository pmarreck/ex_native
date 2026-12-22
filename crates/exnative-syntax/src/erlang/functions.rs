//! Function heads shadow captured names. The body may still refer to
//! bindings from the creation site that the function didn't shadow.
use super::{Mode, Parser, Result, Term, Token};

impl Parser<'_> {
    // A non-capturing named fun becomes a private function and a local
    // capture. Its generated name is outside the accepted source language.
    // Free variables in the helper remain unbound and fail expansion.
    fn recursive_function(&mut self, t: Token<'_>) -> Result<Term> {
        let name = self.peek();
        if self.recursive.is_some() || name.text == "_" {
            return Err(name.error("unsupported nested or unnamed recursive function"));
        }
        let local = format!("-erl-fun-{}-", self.index);
        let outer = std::mem::take(&mut self.bound);
        let mut arity = None;
        loop {
            self.require(name.text)?;
            self.require("(")?;
            self.bound.clear();
            let args = self.arguments(")", Mode::Pattern)?;
            let count = args.len();
            if arity.replace(count).is_some_and(|first| first != count) {
                return Err(name.error("recursive function clause arities differ"));
            }
            self.recursive = Some((name.text.to_owned(), local.clone(), count));
            self.bind();
            if self.bound.contains(name.text) {
                return Err(name.error("recursive function name shadowed"));
            }
            let mut head = t.call(&local, args);
            if self.eat("when") {
                head = t.call("when", vec![head, self.guard()?]);
            }
            self.require("->")?;
            let value = self.sequence()?;
            self.helpers
                .push(t.call("defp", vec![head, Term::keywords(vec![("do", value)])]));
            if self.eat("end") {
                break;
            }
            self.require(";")?;
        }
        self.recursive = None;
        self.bound = outer;
        let function = Term::call(Term::atom(&local), name.meta(), Term::atom("nil"));
        let count = arity.ok_or_else(|| name.error("missing recursive function clause"))?;
        Ok(t.call(
            "&",
            vec![t.call("/", vec![function, Term::int(count as i64)])],
        ))
    }
    pub(super) fn anonymous(&mut self, token: Token<'_>) -> Result<Term> {
        if self.peek().atom().is_some() {
            // A literal remote reference is a capture, never a call to
            // the named function while constructing the fun.
            let module = self.name()?;
            let separator = self.peek();
            self.require(":")?;
            let (function, arity) = self.signature("/")?;
            let target = separator.remote(Term::atom(&module), &function, Vec::new());
            return Ok(token.call(
                "&",
                vec![token.call("/", vec![target, Term::int(arity as i64)])],
            ));
        }
        if self.peek().variable() {
            return self.recursive_function(token);
        }
        let outer = std::mem::take(&mut self.bound);
        let mut arity = None;
        let mut clauses = Vec::new();
        loop {
            let open = self.peek();
            self.require("(")?;
            self.bound.clear();
            let mut args = self.arguments(")", Mode::Pattern)?;
            if arity.replace(args.len()).is_some_and(|n| n != args.len()) {
                return Err(open.error("anonymous function clause arities differ"));
            }
            self.bind();
            self.bound.extend(outer.iter().cloned());
            if self.eat("when") {
                args.push(self.guard()?);
                args = vec![open.call("when", args)];
            }
            let arrow = self.peek();
            self.require("->")?;
            clauses.push(arrow.call("->", vec![Term::list(args), self.sequence()?]));
            if self.eat("end") {
                break;
            }
            self.require(";")?;
        }
        self.bound = outer;
        Ok(token.call("fn", clauses))
    }
}

#[cfg(test)]
mod tests {
    use crate::{diff::elixir_like, erlang::module};

    #[test]
    fn remote_capture_requires_a_static_signature() {
        for invalid in [
            "fun example:name/256",
            "fun example:name/X",
            "fun example:F/0",
            "fun m:name",
        ] {
            assert!(
                module(&format!("-module(m). f()->{invalid}.")).is_err(),
                "{invalid}"
            );
        }
        let parsed = module("-module(m). f()->fun remote:call/2.").unwrap();
        assert_eq!(parsed.definitions.len(), 1);
    }

    #[test]
    fn captures_and_parameters_are_separate() {
        let tree =
            module("-module(m). f(X,Y) -> F = fun(X) when X > Y -> X; (_) -> Y end, X = F(Y).")
                .unwrap();
        let text = elixir_like(&tree.forms);
        assert_eq!(text.matches(":^,").count(), 1);
        assert!(text.contains(":fn,"));
        assert!(text.contains(":.,"));
        assert!(module("-module(m). f() -> fun(X) -> X; (A,B) -> A+B end.").is_err());
    }
}

#[cfg(test)]
mod recursion {
    use crate::{diff::elixir_like, erlang::module};
    #[test]
    fn named_functions_have_private_recursion_and_fixed_arity() {
        let tree = module("-module(m). f(L) -> F = fun Loop([], A) -> A; Loop([H|T], A) -> Loop(T,H+A) end, F(L,0).").unwrap();
        let text = elixir_like(&tree.forms);
        assert_eq!(text.matches("-erl-fun-").count(), 4);
        assert_eq!(text.matches(":defp,").count(), 3);
        for body in [
            "Loop(X) -> Loop()",
            "Loop(X) -> X; Loop() -> ok",
            "Loop(Loop) -> Loop",
        ] {
            assert!(module(&format!("-module(m). f() -> fun {body} end.")).is_err());
        }
    }
}
