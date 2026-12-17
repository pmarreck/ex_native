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

    // Elixir's quoted form puts the generator arrow on the last segment,
    // with earlier segments next to it inside the bitstring constructor.
    pub(super) fn binary_generator(&mut self, t: Token<'_>, body: Term) -> Result<Term> {
        let start = self.take()?;
        if start.text != "<<" {
            return Err(start.error("expected an Erlang bitstring generator"));
        }
        let mut fields = self.segments(Mode::Value)?;
        let last = fields
            .pop()
            .ok_or_else(|| start.error("empty bitstring generator"))?;
        let arrow = self.peek();
        self.require(">>")?;
        self.require("<=")?;
        let source = self.expression(0, Mode::Value)?;
        self.require(">>")?;
        fields.push(arrow.call("<-", vec![last, source]));
        let generator = start.call("<<>>", fields);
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
