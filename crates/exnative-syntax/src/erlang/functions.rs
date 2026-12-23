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
    fn capture_atom_or_var(&mut self) -> Result<(Option<String>, Term)> {
        let tok = self.take()?;
        if let Some(atom) = tok.atom() {
            Ok((Some(atom.to_owned()), Term::atom(atom)))
        } else if tok.variable() && tok.text != "_" {
            if super::expression::is_reserved_var(tok.text) {
                return Err(tok.error("reserved quoted variable name"));
            }
            Ok((
                None,
                Term::call(Term::atom(tok.text), tok.meta(), Term::atom("nil")),
            ))
        } else {
            Err(tok.error("expected an Erlang atom or variable"))
        }
    }

    fn capture_arity(&mut self) -> Result<(Option<usize>, Term)> {
        let tok = self.take()?;
        if tok.variable() && tok.text != "_" {
            if super::expression::is_reserved_var(tok.text) {
                return Err(tok.error("reserved quoted variable name"));
            }
            return Ok((
                None,
                Term::call(Term::atom(tok.text), tok.meta(), Term::atom("nil")),
            ));
        }
        let n = tok
            .text
            .parse::<usize>()
            .ok()
            .filter(|&n| n <= 255)
            .ok_or_else(|| tok.error("invalid function arity"))?;
        Ok((Some(n), Term::int(n as i64)))
    }

    pub(super) fn anonymous(&mut self, token: Token<'_>) -> Result<Term> {
        let next_is_colon = self
            .tokens
            .get(self.index + 1)
            .is_some_and(|next| next.text == ":");
        if next_is_colon && (self.peek().atom().is_some() || self.peek().variable()) {
            let (static_mod, mod_term) = self.capture_atom_or_var()?;
            let separator = self.take()?;
            let (static_fun, fun_term) = self.capture_atom_or_var()?;
            self.require("/")?;
            let (static_arity, arity_term) = self.capture_arity()?;
            if let (Some(module), Some(function), Some(arity)) =
                (static_mod, static_fun, static_arity)
            {
                let target = separator.remote(Term::atom(&module), &function, Vec::new());
                return Ok(token.call(
                    "&",
                    vec![token.call("/", vec![target, Term::int(arity as i64)])],
                ));
            }
            return Ok(token.remote(
                Term::atom("erlang"),
                "make_fun",
                vec![mod_term, fun_term, arity_term],
            ));
        }
        if self.peek().atom().is_some() {
            // A literal local reference is a capture, never a call
            // while constructing the fun.
            let first_tok = self.peek();
            let first = self.name()?;
            let separator = self.peek();
            self.require("/")?;
            let arity_tok = self.take()?;
            let arity = arity_tok
                .text
                .parse::<usize>()
                .ok()
                .filter(|&n| n <= 255)
                .ok_or_else(|| arity_tok.error("invalid function arity"))?;
            let target = if super::expression::builtin(&first, arity) {
                separator.remote(Term::atom("erlang"), &first, Vec::new())
            } else {
                self.calls
                    .entry((first.clone(), arity))
                    .or_insert(first_tok);
                Term::call(Term::atom(&first), first_tok.meta(), Term::atom("nil"))
            };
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
    fn remote_and_dynamic_captures_validate_arity_and_shape() {
        for invalid in ["fun example:name/256", "fun example:_/0", "fun m:name"] {
            assert!(
                module(&format!("-module(m). f()->{invalid}.")).is_err(),
                "{invalid}"
            );
        }
        let parsed = module("-module(m). f()->fun remote:call/2.").unwrap();
        assert_eq!(parsed.definitions.len(), 1);
        let dynamic = module("-module(m). f(M, F, A)->fun M:F/A.").unwrap();
        assert!(elixir_like(&dynamic.forms).contains(":make_fun"));
        let local = module("-module(m). f()->{fun g/1, fun is_atom/1}. g(X)->X.").unwrap();
        assert_eq!(local.definitions.len(), 2);
        assert!(
            module("-module(m). f()->fun missing/1.")
                .unwrap_err()
                .contains("undefined Erlang function missing/1")
        );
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
