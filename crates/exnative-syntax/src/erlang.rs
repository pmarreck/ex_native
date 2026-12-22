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
mod macros;
mod records;
mod specifications;
mod strings;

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
    specifications: BTreeSet<Signature>,
    types: specifications::LocalTypes<'a>,
    module_doc: bool,
    pending_doc: bool,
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
    module_with_headers(source, None, |_, _, _| {
        Err("header resolver unavailable".into())
    })
}

/// Use the target OTP major version for release tests when supplied.
/// The project loader supplies the including header path (if nested),
/// requested name and whether this is an include_lib directive. It returns
/// the resolved source identity and contents. No VM code path is consulted.
pub fn module_with_headers(
    source: &str,
    otp_release: Option<&str>,
    load: impl FnMut(Option<&str>, &str, bool) -> Result<(String, String)>,
) -> Result<Module> {
    module_at(source, None, otp_release, load)
}

/// Use the supplied source path for FILE in the main module. Included
/// forms use their resolved header identity until the include ends.
pub fn module_at(
    source: &str,
    path: Option<&str>,
    otp_release: Option<&str>,
    mut load: impl FnMut(Option<&str>, &str, bool) -> Result<(String, String)>,
) -> Result<Module> {
    let input = lex::tokens(source)?;
    let lines = macros::line_numbers(&input);
    let storage = macros::storage(&input);
    let file = path.map(macros::quoted_file);
    let parser = Parser {
        tokens: macros::preprocess(
            &input,
            &lines,
            &storage,
            file.as_deref(),
            otp_release,
            &mut load,
        )?,
        index: 0,
        depth: 0,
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
    parser.module()
}

impl<'a> Parser<'a> {
    // These options have no runtime effect. Validate every named function,
    // including unreachable ones. Do not discard other compiler options,
    // such as parse transforms, which can change the program.
    fn function_attribute(&mut self, attribute: Token<'a>) -> Result<()> {
        let option = match attribute.text {
            "spec" => return self.specification(),
            "type" => return self.type_declaration(),
            "export_type" if self.definitions.is_empty() => return self.type_exports(),
            "doc" | "moduledoc" => return self.documentation(attribute),
            "compile" => "inline",
            "dialyzer" => "nowarn_function",
            _ => return Err(attribute.error("unsupported Erlang attribute after function")),
        };
        self.require("(")?;
        self.one_or_list(|parser| {
            if !parser.eat("{") || !parser.eat(option) {
                return Err(parser
                    .peek()
                    .error(format!("unsupported Erlang {} attribute", attribute.text)));
            }
            parser.require(",")?;
            parser.one_or_list(|parser| {
                let at = parser.peek();
                let tuple = parser.eat("{");
                let signature = parser.signature(if tuple { "," } else { "/" })?;
                if tuple {
                    parser.require("}")?;
                }
                parser.calls.entry(signature).or_insert(at);
                Ok(())
            })?;
            parser.require("}")
        })?;
        self.require(")")?;
        self.require(".")
    }

    fn one_or_list(&mut self, mut item: impl FnMut(&mut Self) -> Result<()>) -> Result<()> {
        if !self.eat("[") {
            return item(self);
        }
        if !self.eat("]") {
            loop {
                item(self)?;
                if self.eat("]") {
                    break;
                }
                self.require(",")?;
            }
        }
        Ok(())
    }

    fn signature(&mut self, separator: &str) -> Result<Signature> {
        let name = self.name()?;
        self.require(separator)?;
        let arity = self.take()?;
        let n = arity
            .text
            .parse::<usize>()
            .ok()
            .filter(|&n| n <= 255)
            .ok_or_else(|| arity.error("invalid function arity"))?;
        Ok((name, n))
    }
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
        let module = self.name()?;
        self.require(")")?;
        self.require(".")?;
        let mut body = Vec::new();
        while self.eat("-") {
            let attribute = self.take()?;
            if matches!(
                attribute.text,
                "dialyzer" | "compile" | "spec" | "doc" | "moduledoc" | "type" | "export_type"
            ) {
                self.function_attribute(attribute)?;
                continue;
            }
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
            if self.eat("-") {
                let attribute = self.take()?;
                self.function_attribute(attribute)?;
                continue;
            }
            self.function(&mut body)?;
            self.pending_doc = false;
        }
        if let Some((name, arity)) = self.exports.difference(&self.definitions).next() {
            return Err(location.error(format!("missing exported function {name}/{arity}")));
        }
        self.types.validate()?;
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
                let signature = self.signature("/")?;
                self.exports.insert(signature);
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
    fn inline_and_dialyzer_check_targets_without_adding_calls() {
        let base = "-module(m).\nf() -> ok. g(X) -> X.\n";
        let forms = module(base).unwrap().forms;
        for attribute in [
            "-compile({inline, [f/0, g/1]}).",
            "-compile({inline, [{g,1}, f/0]}).",
            "-compile({inline, f/0}).",
            "-compile({inline, []}).",
            "-compile([]).",
            "-dialyzer([]).",
            "-dialyzer({nowarn_function, [g/1]}).",
            "-dialyzer([{nowarn_function, f/0}]).",
        ] {
            assert_eq!(module(&format!("{base}{attribute}")).unwrap().forms, forms);
        }
        module("-module(m). -compile({inline,[impl_get/0]}). impl_get() -> ok.").unwrap();
        for (attribute, reason) in [
            (
                "-compile({inline, [f/0, g/0]}).",
                "undefined Erlang function g/0",
            ),
            (
                "-compile({inline, [abs/1]}).",
                "undefined Erlang function abs/1",
            ),
            ("-compile({inline, [{f,256}]}).", "invalid function arity"),
            ("-compile({parse_transform, m}).", "unsupported"),
            ("-compile([inline, export_all]).", "unsupported"),
            (
                "-compile([{inline,[f/0]}, export_all]).",
                "found export_all",
            ),
            (
                "-compile({inline,[f/0, g/2]}).",
                "undefined Erlang function g/2",
            ),
            ("-dialyzer([{nowarn_function,g/1},unknown]).", "unsupported"),
        ] {
            let error = module(&format!("{base}{attribute}")).unwrap_err();
            assert!(error.contains(reason), "{attribute}: {error}");
        }
    }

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

#[cfg(test)]
mod preprocessing;

#[cfg(test)]
// An explicit expansion writes each expression in a different column.
// Compare the trees including line metadata, ignoring only columns.
fn clear_columns(term: &mut Term) {
    match term {
        Term::Tuple(items) if matches!(items.as_slice(), [Term::Atom(key), Term::Integer(_)] if key == "column") =>
        {
            items[1] = Term::Integer(0.into());
        }
        Term::Tuple(items) | Term::List { items, .. } => items.iter_mut().for_each(clear_columns),
        _ => {}
    }
}
