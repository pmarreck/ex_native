//! A record is a tuple in declaration order. A match ignores omitted
//! fields, construction supplies defaults, and update checks tag and size.
use super::{BTreeMap, Fields, Mode, Parser, Result, Term, Token};

impl Parser<'_> {
    pub(super) fn record_declaration(&mut self) -> Result<()> {
        let token = self.peek();
        let name = self.name()?;
        self.require(",")?;
        self.require("{")?;
        let mut fields = Fields::new();
        if !self.eat("}") {
            loop {
                let at = self.peek();
                let key = self.name()?;
                if fields.iter().any(|(field, _)| field == &key) {
                    return Err(at.error("duplicate record field"));
                }
                let value = if self.eat("=") {
                    self.expression(0, Mode::Value)?
                } else {
                    Term::atom("undefined")
                };
                if !matches!(value, Term::Integer(_) | Term::Atom(_)) {
                    return Err(at.error("expected an integer or atom record default"));
                }
                fields.push((key, value));
                if self.eat("}") {
                    break;
                }
                self.require(",")?;
            }
        }
        if self.records.insert(name, fields).is_some() {
            return Err(token.error("duplicate record definition"));
        }
        Ok(())
    }

    fn fields(&mut self, name: &str, mode: Mode) -> Result<BTreeMap<String, Term>> {
        if !self.records.contains_key(name) {
            return Err(self.peek().error(format!("unknown record {name}")));
        }
        self.require("{")?;
        let mut fields = BTreeMap::new();
        if !self.eat("}") {
            loop {
                let at = self.peek();
                let key = self.name()?;
                if !self.records[name].iter().any(|(field, _)| field == &key) {
                    return Err(at.error("unknown record field"));
                }
                self.require("=")?;
                if fields.insert(key, self.expression(0, mode)?).is_some() {
                    return Err(at.error("duplicate record field"));
                }
                if self.eat("}") {
                    break;
                }
                self.require(",")?;
            }
        }
        Ok(fields)
    }

    pub(super) fn record_literal(&mut self, t: Token<'_>, mode: Mode) -> Result<Term> {
        let name = self.name()?;
        let mut fields = self.fields(&name, mode)?;
        let mut tuple = vec![Term::atom(&name)];
        for (key, default) in &self.records[&name] {
            tuple.push(fields.remove(key).unwrap_or_else(|| match mode {
                Mode::Pattern => Term::call(Term::atom("_"), t.meta(), Term::atom("nil")),
                Mode::Value => default.clone(),
            }));
        }
        Ok(t.call("{}", tuple))
    }

    pub(super) fn record_update(&mut self, t: Token<'_>, left: Term) -> Result<Term> {
        let name = self.name()?;
        let mut fields = self.fields(&name, Mode::Value)?;
        let var = |name: &str| {
            Term::call(
                Term::atom(name),
                t.meta(),
                Term::atom("Elixir.ExNative.Erlang"),
            )
        };
        let mut pattern = vec![Term::atom(&name)];
        let mut result = pattern.clone();
        for (index, (key, _)) in self.records[&name].iter().enumerate() {
            let current = var(&format!("record_{index}"));
            pattern.push(current.clone());
            result.push(fields.remove(key).unwrap_or(current));
        }
        let bad = var("invalid_record");
        let reason = t.call("{}", vec![Term::atom("badrecord"), bad.clone()]);
        let error = t.remote(Term::atom("erlang"), "error", vec![reason]);
        let clauses = vec![
            t.call(
                "->",
                vec![
                    Term::list(vec![t.call("{}", pattern)]),
                    t.call("{}", result),
                ],
            ),
            t.call("->", vec![Term::list(vec![bad]), error]),
        ];
        Ok(t.call(
            "case",
            vec![left, Term::keywords(vec![("do", Term::list(clauses))])],
        ))
    }
}
