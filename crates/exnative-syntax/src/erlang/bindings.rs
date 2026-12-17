//! Erlang matches compare against previous bindings. Repeated names
//! inside one pattern are handled by the ordinary pattern expander.
//! Never let an Elixir rebind change the value of an Erlang variable.
use super::{Mode, Parser, Result, Term, Token};

impl Parser<'_> {
    pub(super) fn pattern_variable(&mut self, t: Token<'_>, var: Term) -> Term {
        if self.bound.contains(t.text) {
            return t.call("^", vec![var]);
        }
        if t.text != "_" {
            self.pending.insert(t.text.to_owned());
        }
        var
    }

    pub(super) fn bind(&mut self) {
        self.bound.append(&mut self.pending);
    }

    // Restrict binding expressions to whole statements so flow into later
    // statements is explicit. Skip field initializers and nested delimiters.
    fn starts_match(&self) -> bool {
        let mut nesting = 0;
        for token in &self.tokens[self.index..] {
            match token.text {
                "(" | "[" | "{" | "<<" => nesting += 1,
                ")" | "]" | "}" | ">>" => {
                    if nesting == 0 {
                        return false;
                    }
                    nesting -= 1;
                }
                "case" | "try" | "if" | "receive" | "fun" | "end" | "of" | "catch" | ";" | "." => {
                    return false;
                }
                "," if nesting == 0 => return false,
                "=" if nesting == 0 => return true,
                _ => {}
            }
        }
        false
    }

    pub(super) fn statement(&mut self) -> Result<Term> {
        if !self.starts_match() {
            return self.expression(0, Mode::Value);
        }
        let pattern = self.expression(2, Mode::Pattern)?;
        let new = std::mem::take(&mut self.pending);
        let equal = self.peek();
        self.require("=")?;
        let value = self.expression(0, Mode::Value)?;
        self.bound.extend(new);
        Ok(equal.call("=", vec![pattern, value]))
    }
}

#[cfg(test)]
mod tests {
    use crate::{diff::elixir_like, erlang::module};

    #[test]
    fn pins_previous_matches_and_restores_scope_at_each_clause() {
        let ast = module("-module(m). f(X,Y) -> {A,X} = Y, case A of X -> X; {B,A} -> B; B -> B end; f(B,Y) -> {B,Y}.").unwrap();
        assert_eq!(elixir_like(&ast.forms).matches(":^,").count(), 3);
    }

    #[test]
    fn map_statement_matches_are_patterns() {
        let ast = module("-module(m). f(M) -> #{value := X} = M, X = ok.").unwrap();
        assert_eq!(elixir_like(&ast.forms).matches(":^,").count(), 1);
        assert!(module("-module(m). f(M) -> #{value => X} = M.").is_err());
        assert!(module("-module(m). f() -> {X = 1, X}.").is_err());
    }
}
