//! Independent source reader for Erlang project modules. Emit the same
//! quoted term representation as the Elixir reader. Unsupported syntax
//! stops here, before a partially read module can enter the project.
mod bindings;
mod branches;
mod data;
mod exceptions;
mod expression;
mod filters;
mod functions;
mod lex;
mod records;

use crate::term::Term;
use lex::Token;
use std::collections::{BTreeMap, BTreeSet};

type Result<T> = std::result::Result<T, String>;
type Signature = (String, usize);
type Fields = Vec<(String, Term)>;

struct Parser<'a> {
    tokens: Vec<Token<'a>>,
    index: usize,
    depth: usize,
    exports: BTreeSet<Signature>,
    records: BTreeMap<String, Fields>,
    definitions: BTreeSet<Signature>,
    calls: BTreeMap<Signature, Token<'a>>,
    bound: BTreeSet<String>,
    pending: BTreeSet<String>,
    recursive: Option<(String, String, usize)>,
    helpers: Vec<Term>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Pattern,
    Value,
}

/// Preserve source identity for project validation before macro expansion.
#[derive(Debug)]
pub struct Module {
    pub name: String,
    pub forms: Term,
    pub definitions: BTreeSet<(String, usize)>,
}

/// Parse one complete Erlang module. The caller supplies the filename for
/// diagnostics and for checking the module's identity.
pub fn module(source: &str) -> Result<Module> {
    let parser = Parser {
        tokens: lex::tokens(source)?,
        index: 0,
        depth: 0,
        exports: BTreeSet::new(),
        records: BTreeMap::new(),
        definitions: BTreeSet::new(),
        calls: BTreeMap::new(),
        bound: BTreeSet::new(),
        pending: BTreeSet::new(),
        recursive: None,
        helpers: Vec::new(),
    };
    parser.module()
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Token<'a> {
        self.tokens[self.index]
    }

    fn take(&mut self) -> Result<Token<'a>> {
        let token = self.peek();
        if token.text.is_empty() {
            return Err(token.error("unexpected end of Erlang source"));
        }
        self.index += 1;
        Ok(token)
    }

    fn eat(&mut self, text: &str) -> bool {
        if self.peek().text == text {
            self.index += 1;
            true
        } else {
            false
        }
    }

    fn require(&mut self, text: &str) -> Result<()> {
        if self.eat(text) {
            Ok(())
        } else {
            Err(self.peek().error(format!("expected {text}")))
        }
    }

    fn name(&mut self) -> Result<String> {
        let token = self.take()?;
        token
            .atom()
            .map(str::to_owned)
            .ok_or_else(|| token.error("expected an Erlang atom"))
    }

    fn module(mut self) -> Result<Module> {
        let location = self.peek();
        self.require("-")?;
        self.require("module")?;
        self.require("(")?;
        let identifier = self.peek();
        let module = self.name()?;
        self.require(")")?;
        self.require(".")?;
        // Expand the predefined module atom before parsing attributes
        // or expressions. Reuse the original spelling (including quotes),
        // but locate each substitution at its own question mark.
        let mut write = self.index;
        let mut read = self.index;
        while read < self.tokens.len() {
            let mut token = self.tokens[read];
            if token.text == "?" {
                read += 1;
                if self
                    .tokens
                    .get(read)
                    .is_none_or(|name| name.text != "MODULE")
                {
                    return Err(token.error("unsupported Erlang macro"));
                }
                token.text = identifier.text;
            }
            self.tokens[write] = token;
            write += 1;
            read += 1;
        }
        self.tokens.truncate(write);
        let mut body = Vec::new();
        while self.eat("-") {
            let attribute = self.take()?;
            self.require("(")?;
            match attribute.text {
                "export" => self.exports()?,
                "behaviour" | "behavior" => {
                    let name = Term::atom(&self.name()?);
                    let declaration = attribute.call("behaviour", vec![name]);
                    body.push(attribute.call("@", vec![declaration]));
                }
                "record" => self.record_declaration()?,
                _ => return Err(attribute.error("unsupported Erlang attribute")),
            }
            self.require(")")?;
            self.require(".")?;
        }
        while !self.peek().text.is_empty() {
            self.function(&mut body)?;
        }
        if let Some((name, arity)) = self.exports.difference(&self.definitions).next() {
            return Err(location.error(format!("missing exported function {name}/{arity}")));
        }
        body.extend(self.helpers);
        for ((name, arity), token) in self.calls {
            if !self.definitions.contains(&(name.clone(), arity)) {
                return Err(token.error(format!("undefined Erlang function {name}/{arity}")));
            }
        }
        let forms = location.call(
            "defmodule",
            vec![
                Term::atom(&module),
                Term::keywords(vec![("do", location.call("__block__", body))]),
            ],
        );
        Ok(Module {
            name: module,
            forms,
            definitions: self.definitions,
        })
    }

    fn exports(&mut self) -> Result<()> {
        self.require("[")?;
        if !self.eat("]") {
            loop {
                let name = self.name()?;
                self.require("/")?;
                let arity = self.take()?;
                let n = arity
                    .text
                    .parse::<usize>()
                    .ok()
                    .filter(|&n| n <= 255)
                    .ok_or_else(|| arity.error("invalid exported arity"))?;
                self.exports.insert((name, n));
                if self.eat("]") {
                    break;
                }
                self.require(",")?;
            }
        }
        Ok(())
    }

    fn function(&mut self, body: &mut Vec<Term>) -> Result<()> {
        let mut current = None;
        loop {
            let location = self.peek();
            let name = self.name()?;
            self.require("(")?;
            self.bound.clear();
            let args = self.arguments(")", Mode::Pattern)?;
            if args.len() > 255 || location.text.starts_with('\'') {
                return Err(location.error("unsupported Erlang function head"));
            }
            self.bind();
            let signature = (name.clone(), args.len());
            match &current {
                Some(first) if *first != signature => {
                    return Err(location.error("Erlang function head mismatch"));
                }
                Some(_) => {}
                None => {
                    if !self.definitions.insert(signature.clone()) {
                        return Err(location.error("noncontiguous Erlang definition"));
                    }
                    if expression::builtin(&name, args.len()) {
                        return Err(location.error("redefining an automatic Erlang import"));
                    }
                    current = Some(signature.clone());
                }
            }
            let kind = if self.exports.contains(&signature) {
                "def"
            } else {
                "defp"
            };
            let mut head = location.call(&name, args);
            if self.eat("when") {
                head = location.call("when", vec![head, self.guard()?]);
            }
            self.require("->")?;
            let value = self.sequence()?;
            body.push(location.call(kind, vec![head, Term::keywords(vec![("do", value)])]));
            if self.eat(".") {
                break;
            }
            self.require(";")?;
        }
        Ok(())
    }

    fn arguments(&mut self, close: &str, mode: Mode) -> Result<Vec<Term>> {
        let mut values = Vec::new();
        if !self.eat(close) {
            loop {
                values.push(self.expression(0, mode)?);
                if self.eat(close) {
                    break;
                }
                self.require(",")?;
            }
        }
        Ok(values)
    }

    fn sequence(&mut self) -> Result<Term> {
        let start = self.peek();
        let first = self.statement()?;
        if self.peek().text != "," {
            return Ok(first);
        }
        let mut expressions = vec![first];
        while self.eat(",") {
            expressions.push(self.statement()?);
        }
        Ok(start.call("__block__", expressions))
    }
}

#[cfg(test)]
mod behaviour_tests {
    use super::*;

    #[test]
    fn behaviour_attributes_and_module_references_survive_translation() {
        for key in ["behaviour", "behavior"] {
            let source = format!(
                "-module('A-B'). -{key}(gen_server). me() -> {{?MODULE, '?MODULE', ?MODULE:me()}}."
            );
            let parsed = module(&source).unwrap();
            let forms = crate::diff::elixir_like(&parsed.forms);
            assert!(
                forms.contains(":behaviour") && forms.contains(":gen_server"),
                "{forms}"
            );
            assert_eq!(forms.matches("A-B").count(), 3, "{forms}");
            assert_eq!(forms.matches("?MODULE").count(), 1, "{forms}");
        }
    }

    #[test]
    fn malformed_behaviours_and_unknown_macros_stop_at_source() {
        for source in [
            "-behaviour(Variable).",
            "-behavior(a,b).",
            "f() -> ?OTHER.",
            "f() -> ?",
        ] {
            assert!(
                module(&format!("-module(sample). {source}")).is_err(),
                "{source}"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_incomplete_or_ambiguous_modules() {
        for source in [
            "-module(a). -export([missing/1]).",
            "-module(a). f() -> a; g() -> b.",
            "-module(a). f() -> a. f() -> b.",
            "-module(a). -include(\"x.hrl\"). f() -> a.",
            "-module(a). f() ->",
            "-module(a). f(X) -> X + .",
        ] {
            assert!(module(source).is_err(), "{source}");
        }
    }

    #[test]
    fn exports_only_declared_functions() {
        let tree =
            module("-module(test). -export([go/0]). go() -> add(2). add(N) -> N+1.").unwrap();
        let output = crate::diff::elixir_like(&tree.forms);
        assert!(output.contains(":def,"));
        assert!(output.contains(":defp,"));
        assert!(output.contains(":test"));
    }
}

#[cfg(test)]
mod boundaries {
    use super::*;

    #[test]
    fn local_calls_have_erlang_definitions() {
        let tree = module("-module(m). f() -> g(1). g(X) -> X.").unwrap();
        assert_eq!(tree.name, "m");
        assert_eq!(tree.definitions.len(), 2);
        for (source, reason) in [
            ("f() -> inspect(ok).", "undefined Erlang function inspect/1"),
            ("f() -> f(1).", "undefined Erlang function f/1"),
            ("f(__MODULE__) -> ok.", "reserved quoted variable"),
            ("'__block__'() -> ok.", "unsupported Erlang function head"),
            ("-record(r,{x = self()}).", "record default"),
            (
                "-record(r,{x}). f() -> #r{bad = 1}.",
                "unknown record field",
            ),
            (
                "-record(r,{x}). f() -> #r{x = 1, x = 2}.",
                "duplicate record field",
            ),
        ] {
            let err = module(&format!("-module(m). {source}")).unwrap_err();
            assert!(err.contains(reason), "{err}");
        }
    }

    #[test]
    fn nested_and_left_associative_inputs_have_explicit_limits() {
        for expr in [
            format!("{}1{}", "(".repeat(140), ")".repeat(140)),
            format!("{}1", "1+".repeat(140)),
        ] {
            let err = module(&format!("-module(m). f() -> {expr}.")).unwrap_err();
            assert!(
                err.contains("too long") || err.contains("too deeply"),
                "{err}"
            );
        }
    }
}
