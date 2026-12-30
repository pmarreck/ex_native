//! Data operations with syntax specific to Erlang.
use super::{Mode, Parser, Result, Term, Token};

impl Parser<'_> {
    pub(super) fn number(&mut self, t: Token<'_>) -> Result<Term> {
        if self.eat("#") {
            let base = t
                .text
                .parse::<u32>()
                .ok()
                .filter(|b| (2..=36).contains(b))
                .ok_or_else(|| t.error("invalid Erlang integer base"))?;
            let digits = self.take()?;
            if !t.adjacent(digits, 1) || !digits.text.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return Err(digits.error("expected Erlang integer digits"));
            }
            // A digit followed by letters can span two ordinary tokens.
            let mut number = digits.text.to_owned();
            while t.adjacent(self.peek(), number.len() + 1)
                && self
                    .peek()
                    .text
                    .as_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_alphanumeric)
            {
                number.push_str(self.take()?.text);
            }
            return i64::from_str_radix(&number, base)
                .map(Term::int)
                .map_err(|_| digits.error("invalid or oversized Erlang integer"));
        }
        t.text
            .parse()
            .map(Term::int)
            .map_err(|_| t.error("integer outside supported Erlang range"))
    }

    pub(super) fn update_map(&mut self, t: Token<'_>, mut base: Term) -> Result<Term> {
        loop {
            let key = self.expression(0, Mode::Value)?;
            let function = match self.take()? {
                Token { text: "=>", .. } => "put",
                Token { text: ":=", .. } => "update",
                other => return Err(other.error("expected => or := in Erlang map update")),
            };
            let value = self.expression(0, Mode::Value)?;
            base = t.remote(Term::atom("maps"), function, vec![key, value, base]);
            if self.eat("}") {
                break;
            }
            self.require(",")?;
        }
        Ok(base)
    }

    // Elixir puts the arrow on the last segment in both list and
    // bitstring comprehensions. Preserve the earlier segment bindings.
    pub(super) fn bit_generator_clause(
        &mut self,
        mut pattern: Term,
        arrow: Token<'_>,
    ) -> Result<Term> {
        let Term::Tuple(parts) = &mut pattern else {
            return Err(arrow.error("expected an Erlang bitstring generator"));
        };
        let [Term::Atom(name), _, Term::List { items, tail: None }] = parts.as_mut_slice() else {
            return Err(arrow.error("expected an Erlang bitstring generator"));
        };
        if name != "<<>>" {
            return Err(arrow.error("expected an Erlang bitstring generator"));
        }
        let last = items
            .pop()
            .ok_or_else(|| arrow.error("empty bitstring generator"))?;
        self.require("<=")?;
        let source = self.expression(0, Mode::Value)?;
        items.push(arrow.call("<-", vec![last, source]));
        Ok(pattern)
    }

    pub(super) fn binary_generator(&mut self, t: Token<'_>, body: Term) -> Result<Term> {
        let start = self.take()?;
        if start.text != "<<" {
            return Err(start.error("expected an Erlang bitstring generator"));
        }
        let fields = self.segments(Mode::Value)?;
        self.require(">>")?;
        let generator = self.bit_generator_clause(start.call("<<>>", fields), self.peek())?;
        self.require(">>")?;
        Ok(t.call(
            "for",
            vec![
                generator,
                Term::keywords(vec![("into", Term::binary("")), ("do", body)]),
            ],
        ))
    }
}

#[cfg(test)]
mod tests {
    use crate::{diff::elixir_like, erlang::module};

    #[test]
    fn list_comprehension_accepts_a_bitstring_generator() {
        let tree = module("-module(m). f(N,B) -> [X || <<_:8,X:(8*N)>> <= B].").unwrap();
        let text = elixir_like(&tree.forms);
        assert_eq!(text.matches(":<-").count(), 1);
        assert!(!text.contains("into: "));
        for pattern in ["<<>>", "N", "{A,B}"] {
            assert!(module(&format!("-module(m). f(B) -> [ok || {pattern} <= B].")).is_err());
        }
    }

    #[test]
    fn map_updates_and_bitstring_generators_keep_their_operations() {
        let tree = module("-module(m). f(M,K) -> M#{K => 1, count := 2}. g(B) -> << <<(X bxor 16#55):8>> || <<X:8>> <= B >>.").unwrap();
        let text = elixir_like(&tree.forms);
        for part in [":update", ":put", ":bxor", "85", "into: ", ":<-"] {
            assert!(text.contains(part), "{part}");
        }
        let hex = module("-module(m). hex() -> 16#5a.").unwrap();
        assert!(elixir_like(&hex.forms).contains("90"));
        for expr in ["1#1", "2#3", "16# 55", "37#z", "<< <<X>> || <<>> <= X >>"] {
            assert!(
                module(&format!("-module(m). f(X) -> {expr}.")).is_err(),
                "{expr}"
            );
        }
    }
}
