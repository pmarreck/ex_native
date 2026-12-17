//! Keep Erlang conditionals in guard position. A failed guard (including
//! an exception) selects the next clause. Falling off an if raises if_clause.
use super::{Mode, Parser, Result, Term, Token};

#[derive(Clone, Copy)]
enum Head {
    Pattern,
    Guard,
    Handler,
}

impl Parser<'_> {
    pub(super) fn guard(&mut self) -> Result<Term> {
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
        let mut clauses = vec![];
        let outer = self.bound.clone();
        loop {
            let start = self.peek();
            let mut head = Vec::new();
            if matches!(kind, Head::Handler) {
                let class = self.name()?;
                if !matches!(class.as_str(), "throw" | "error" | "exit") {
                    return Err(start.error("expected Erlang catch class"));
                }
                self.require(":")?;
                head.push(Term::atom(&class));
            }
            if matches!(kind, Head::Guard) {
                head.push(start.call("when", vec![Term::atom("true"), self.guard()?]));
            } else {
                head.push(self.expression(0, Mode::Pattern)?);
                self.bind();
                if self.eat("when") {
                    head.push(self.guard()?);
                    head = vec![start.call("when", head)];
                }
            }
            let arrow = self.peek();
            self.require("->")?;
            clauses.push(arrow.call("->", vec![Term::list(head), self.sequence()?]));
            self.bound.clone_from(&outer);
            if !self.eat(";") {
                break;
            }
        }
        Ok(clauses)
    }

    pub(super) fn branch(&mut self, t: Token<'_>) -> Result<Term> {
        let result = match t.text {
            "case" => {
                let value = self.expression(0, Mode::Value)?;
                self.require("of")?;
                let clauses = self.clauses(Head::Pattern)?;
                t.call(
                    "case",
                    vec![value, Term::keywords(vec![("do", Term::list(clauses))])],
                )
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
