//! A record is a tuple in declaration order. A match ignores omitted
//! fields, construction supplies defaults, and update checks tag and size.
use super::{
    BTreeMap, BTreeSet, Fields, Mode, Parser, Result, Term, Token, lex, macros, specifications,
};

/// Extract the fields and literal defaults of `-record(record_name, {...}).`
/// from an Erlang header file, preprocessing `-define`/`-ifdef`/`-include`.
pub fn extract_record(
    source: &str,
    path: Option<&str>,
    record_name: &str,
    mut load: impl FnMut(Option<&str>, &str, bool) -> Result<(String, String)>,
) -> Result<Option<Vec<(String, Term)>>> {
    let input = lex::tokens(source)?;
    let lines = macros::line_numbers(&input);
    let storage = macros::storage(&input);
    let file = path.map(macros::quoted_file);
    let mut parser = Parser {
        tokens: macros::preprocess(
            &input,
            &lines,
            &storage,
            file.as_deref(),
            Some("28"),
            &mut load,
        )?,
        index: 0,
        depth: 0,
        in_guard: false,
        exports: BTreeSet::new(),
        specifications: BTreeSet::new(),
        types: specifications::LocalTypes::default(),
        module_doc: false,
        pending_doc: false,
        records: BTreeMap::new(),
        definitions: BTreeSet::new(),
        calls: BTreeMap::new(),
        bound: BTreeSet::new(),
        pending: BTreeSet::new(),
        recursive: None,
        helpers: Vec::new(),
    };
    while !parser.peek().text.is_empty() {
        if parser.eat("-") && parser.eat("record") && parser.eat("(") {
            parser.record_declaration()?;
            parser.require(")")?;
            parser.require(".")?;
            continue;
        }
        while !parser.peek().text.is_empty() {
            if parser.take()?.text == "." {
                break;
            }
        }
    }
    Ok(parser.records.remove(record_name))
}

struct Initializers {
    fields: BTreeMap<String, Term>,
    fill: Option<Term>,
}

fn is_literal_default(term: &Term) -> bool {
    match term {
        Term::Integer(_) | Term::Atom(_) | Term::Binary(_) | Term::Float(_) => true,
        Term::List { items, tail: None } => items.iter().all(is_literal_default),
        Term::Tuple(parts) => match parts.as_slice() {
            [Term::Atom(op), _, Term::List { items, tail: None }]
                if matches!(op.as_str(), "<<>>" | "{}") =>
            {
                items.iter().all(is_literal_default)
            }
            _ => false,
        },
        Term::BitBinary { .. } | Term::List { .. } | Term::Map(_) => false,
    }
}

impl Parser<'_> {
    // Bare _ fills every unmentioned field. The quoted atom '_' can
    // itself be a declared field. OTP treats the two as distinct for
    // expansion but rejects using both in the same initializer.
    fn fields(&mut self, name: &str, mode: Mode, update: bool) -> Result<Initializers> {
        let Some(definition) = self.records.get(name) else {
            return Err(self.peek().error(format!("unknown record {name}")));
        };
        let count = definition.len();
        self.require("{")?;
        let mut fields = BTreeMap::new();
        let mut fill = None;
        if !self.eat("}") {
            loop {
                let at = self.peek();
                if self.eat("_") {
                    if update {
                        return Err(at.error("wildcard in record update"));
                    }
                    if fill.is_some() || fields.contains_key("_") {
                        return Err(at.error("duplicate record wildcard"));
                    }
                    self.require("=")?;
                    fill = Some(self.expression(0, mode)?);
                } else {
                    let key = self.name()?;
                    if !self.records[name].iter().any(|(field, _)| field == &key) {
                        return Err(at.error("unknown record field"));
                    }
                    self.require("=")?;
                    if (key == "_" && fill.is_some())
                        || fields.insert(key, self.expression(0, mode)?).is_some()
                    {
                        return Err(at.error("duplicate record field"));
                    }
                }
                if self.eat("}") {
                    break;
                }
                self.require(",")?;
            }
        }
        if mode == Mode::Pattern && fill.is_some() && fields.len() == count {
            return Err(self.peek().error("unused wildcard in record pattern"));
        }
        Ok(Initializers { fields, fill })
    }

    fn field_index(&mut self, name: &str) -> Result<usize> {
        let at = self.peek();
        let field = self.name()?;
        self.records
            .get(name)
            .ok_or_else(|| at.error(format!("unknown record {name}")))?
            .iter()
            .position(|(key, _)| *key == field)
            .ok_or_else(|| at.error("unknown record field"))
    }

    // Type annotations constrain static analysis, never tuple layout or
    // matching. Parse the supported forms instead of skipping to a comma,
    // so malformed fields and unsupported types cannot disappear.
    fn field_type(&mut self) -> Result<()> {
        let mut vars = BTreeMap::new();
        self.spec_type_in(&mut vars, 0, "unsupported Erlang record field type")
    }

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
                if !is_literal_default(&value) {
                    return Err(at.error("expected a literal record default"));
                }
                if self.eat("::") {
                    self.field_type()?;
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

    pub(super) fn record_literal(&mut self, t: Token<'_>, mode: Mode) -> Result<Term> {
        let name = self.name()?;
        if self.eat(".") {
            // Tuple positions are one-based and the tag occupies slot one.
            return Ok(Term::int(self.field_index(&name)? as i64 + 2));
        }
        let Initializers { mut fields, fill } = self.fields(&name, mode, false)?;
        let mut tuple = vec![Term::atom(&name)];
        for (key, default) in &self.records[&name] {
            tuple.push(
                fields
                    .remove(key)
                    .or_else(|| fill.clone())
                    .unwrap_or_else(|| match mode {
                        Mode::Pattern => Term::call(Term::atom("_"), t.meta(), Term::atom("nil")),
                        Mode::Value => default.clone(),
                    }),
            );
        }
        Ok(t.call("{}", tuple))
    }

    pub(super) fn record_update(&mut self, t: Token<'_>, left: Term) -> Result<Term> {
        let name = self.name()?;
        let (projection, mut fields) = if self.eat(".") {
            (Some(self.field_index(&name)?), BTreeMap::new())
        } else {
            (None, self.fields(&name, Mode::Value, true)?.fields)
        };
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
        let success = match projection {
            Some(index) => result.swap_remove(index + 1),
            None => t.call("{}", result),
        };
        let bad = var("invalid_record");
        let reason = t.call("{}", vec![Term::atom("badrecord"), bad.clone()]);
        let error = t.remote(Term::atom("erlang"), "error", vec![reason]);
        let clauses = vec![
            t.call("->", vec![Term::list(vec![t.call("{}", pattern)]), success]),
            t.call("->", vec![Term::list(vec![bad]), error]),
        ];
        Ok(t.call(
            "case",
            vec![left, Term::keywords(vec![("do", Term::list(clauses))])],
        ))
    }
}

#[cfg(test)]
mod tests {
    use crate::{erlang::module, term::Term};

    fn forms(source: &str) -> Term {
        let mut forms = module(&format!(
            "-module(t). -record(r, {{a=1, b=2, c=3}}).\n{source}"
        ))
        .unwrap()
        .forms;
        crate::erlang::clear_columns(&mut forms);
        forms
    }

    #[test]
    fn wildcard_initializes_each_omitted_field() {
        for body in ["#r{b=42, _='_'}", "#r{_='_', b=42}"] {
            assert_eq!(
                forms(&format!("f() -> {body}.")),
                forms("f() -> #r{a='_',b=42,c='_'}.")
            );
        }
        assert_eq!(
            forms("f() -> #r{_=tick(),b=42}. tick()->ok."),
            forms("f() -> #r{a=tick(),b=42,c=tick()}. tick()->ok.")
        );
        assert_eq!(
            forms("f(#r{_=V,b=42}) -> V."),
            forms("f(#r{a=V,b=42,c=V}) -> V.")
        );
        assert_eq!(
            forms("f() -> #r{a=4,b=5,c=6,_=8}."),
            forms("f() -> #r{a=4,b=5,c=6}.")
        );
    }

    #[test]
    fn wildcard_and_quoted_underscore_are_distinct() {
        let record = |fields: &str| {
            module(&format!(
                "-module(t). -record(r, {{'_', x}}). f() -> #r{{{fields}}}."
            ))
        };
        for (input, explicit) in [("'_'=1", "'_'=1,x=undefined"), ("_=2", "'_'=2,x=2")] {
            assert_eq!(
                record(input).unwrap().forms,
                record(explicit).unwrap().forms
            );
        }
        for fields in ["'_'=1,_=2", "_=2,'_'=1"] {
            assert!(record(fields).unwrap_err().contains("duplicate"));
        }
        for (body, reason) in [
            ("f() -> #r{_=1,_=2}.", "duplicate"),
            ("f(R) -> R#r{_=1}.", "update"),
            ("f(#r{a=1,_=V}) -> V.", "wildcard"),
            (
                "f() -> ok. -dialyzer({nowarn_function,absent/0}).",
                "undefined",
            ),
            ("f() -> ok. -dialyzer({unknown,f/0}).", "unsupported"),
            ("f() -> ok. -export([f/0]).", "attribute"),
        ] {
            let error = module(&format!("-module(t). -record(r, {{a}}). {body}")).unwrap_err();
            assert!(error.contains(reason), "{body}: {error}");
        }
        assert_eq!(
            forms("f() -> ok. -dialyzer({nowarn_function,f/0})."),
            forms("f() -> ok.")
        );
    }
}
