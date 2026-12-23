//! Validate the supported Erlang specification grammar without treating
//! a type annotation as a runtime test or a remote type as a call.
use super::{BTreeMap, Parser, Result, Token};

type Variables<'a> = BTreeMap<&'a str, (Token<'a>, usize)>;
fn builtin(name: &str) -> bool {
    matches!(
        name,
        "any"
            | "arity"
            | "atom"
            | "binary"
            | "bitstring"
            | "boolean"
            | "byte"
            | "char"
            | "dynamic"
            | "float"
            | "function"
            | "identifier"
            | "integer"
            | "iodata"
            | "iolist"
            | "list"
            | "map"
            | "maybe_improper_list"
            | "mfa"
            | "module"
            | "neg_integer"
            | "nil"
            | "no_return"
            | "node"
            | "non_neg_integer"
            | "none"
            | "nonempty_binary"
            | "nonempty_bitstring"
            | "nonempty_improper_list"
            | "nonempty_list"
            | "nonempty_maybe_improper_list"
            | "nonempty_string"
            | "number"
            | "pid"
            | "port"
            | "pos_integer"
            | "reference"
            | "string"
            | "term"
            | "timeout"
            | "tuple"
    )
}

#[derive(Default)]
pub(super) struct LocalTypes<'a> {
    names: super::BTreeSet<super::Signature>,
    references: BTreeMap<super::Signature, (Token<'a>, &'static str)>,
}

impl LocalTypes<'_> {
    // The compiler permits references to later types and recursive
    // declarations. Check their names once all forms have been read.
    pub(super) fn validate(self) -> Result<()> {
        for ((name, arity), (site, context)) in self.references {
            if !(self.names.contains(&(name.clone(), arity)) || (arity == 0 && builtin(&name))) {
                return Err(site.error(format!("{context}: undefined type {name}/{arity}")));
            }
        }
        Ok(())
    }
}

fn validate_variables(vars: Variables<'_>) -> Result<()> {
    for (token, count) in vars.values() {
        if *count == 1 && !token.text.starts_with('_') {
            return Err(token.error("singleton Erlang type variable"));
        }
    }
    Ok(())
}

impl<'a> Parser<'a> {
    pub(super) fn type_declaration(&mut self) -> Result<()> {
        self.pending_doc = false;
        let at = self.peek();
        let name = self.name()?;
        self.require("(")?;
        self.require(")")?;
        if !self.types.names.insert((name, 0)) {
            return Err(at.error("duplicate Erlang type declaration"));
        }
        self.require("::")?;
        let mut variables = Variables::new();
        self.spec_type(&mut variables, 0)?;
        self.require(".")?;
        validate_variables(variables)
    }

    pub(super) fn type_exports(&mut self) -> Result<()> {
        self.require("(")?;
        self.require("[")?;
        if !self.eat("]") {
            loop {
                let at = self.peek();
                let signature = self.signature("/")?;
                self.types
                    .references
                    .entry(signature)
                    .or_insert((at, "invalid Erlang type export"));
                if self.eat("]") {
                    break;
                }
                self.require(",")?;
            }
        }
        self.require(")")?;
        self.require(".")
    }

    fn map_type(&mut self, vars: &mut Variables<'a>, depth: usize) -> Result<()> {
        if self.eat("}") {
            return Ok(());
        }
        loop {
            self.spec_type(vars, depth)?;
            if !self.eat(":=") {
                self.require("=>")?;
            }
            self.spec_type(vars, depth)?;
            if self.eat("}") {
                return Ok(());
            }
            self.require(",")?;
        }
    }
}

impl<'a> Parser<'a> {
    // Strings were checked by the lexer. Consume them without building
    // character lists for text that never reaches executable code.
    pub(super) fn documentation(&mut self, attribute: Token<'a>) -> Result<()> {
        self.require("(")?;
        // OTP merges metadata such as since with a description. Only a
        // second description (including false or hidden) conflicts.
        if self.peek().text == "#" {
            self.attribute_value()?;
            self.require(")")?;
            return self.require(".");
        }
        let seen = if attribute.text == "moduledoc" {
            &mut self.module_doc
        } else {
            &mut self.pending_doc
        };
        if std::mem::replace(seen, true) {
            return Err(attribute.error("duplicate Erlang documentation attribute"));
        }
        if self.peek().text.starts_with('"') {
            while self.peek().text.starts_with('"') {
                self.take()?;
            }
        } else if !self.eat("false") && !self.eat("true") && !self.eat("hidden") {
            return Err(self.peek().error("unsupported Erlang documentation value"));
        }
        self.require(")")?;
        self.require(".")
    }

    pub(super) fn specification(&mut self) -> Result<()> {
        let at = self.peek();
        let name = self.name()?;
        self.require("(")?;
        let mut variables = Variables::new();
        let arity = self.type_sequence(")", &mut variables, 0)?;
        self.require("->")?;
        self.spec_type(&mut variables, 0)?;
        if self.eat("when") {
            loop {
                if !self.peek().variable() || self.peek().text == "_" {
                    return Err(self.peek().error("expected an Erlang type variable"));
                }
                self.type_variable(&mut variables)?;
                self.require("::")?;
                self.spec_type(&mut variables, 0)?;
                if !self.eat(",") {
                    break;
                }
            }
        }
        self.require(".")?;
        validate_variables(variables)?;
        let signature = (name, arity);
        if !self.specifications.insert(signature.clone()) {
            return Err(at.error("duplicate Erlang function specification"));
        }
        self.calls.entry(signature).or_insert(at);
        Ok(())
    }

    fn type_variable(&mut self, variables: &mut Variables<'a>) -> Result<()> {
        let token = self.take()?;
        variables.entry(token.text).or_insert((token, 0)).1 += 1;
        Ok(())
    }

    fn type_sequence(
        &mut self,
        end: &str,
        vars: &mut Variables<'a>,
        depth: usize,
    ) -> Result<usize> {
        if self.eat(end) {
            return Ok(0);
        }
        let mut count = 0;
        loop {
            self.spec_type(vars, depth)?;
            count += 1;
            if self.eat(end) {
                return Ok(count);
            }
            self.require(",")?;
        }
    }

    pub(super) fn spec_type_in(
        &mut self,
        vars: &mut Variables<'a>,
        depth: usize,
        unsupported: &'static str,
    ) -> Result<()> {
        if depth >= 128 {
            return Err(self.peek().error("Erlang type nesting limit"));
        }
        loop {
            if self.eat("[") {
                if !self.eat("]") {
                    self.spec_type_in(vars, depth + 1, unsupported)?;
                    if self.eat(",") {
                        self.require("...")?;
                    }
                    self.require("]")?;
                }
            } else if self.eat("{") {
                self.type_sequence_in("}", vars, depth + 1, unsupported)?;
            } else if self.eat("fun") {
                self.require("(")?;
                if !self.eat(")") {
                    self.require("(")?;
                    self.type_sequence_in(")", vars, depth + 1, unsupported)?;
                    self.require("->")?;
                    self.spec_type_in(vars, depth + 1, unsupported)?;
                    self.require(")")?;
                }
            } else if self.eat("#") {
                if self.eat("{") {
                    self.map_type(vars, depth + 1)?;
                } else {
                    let at = self.peek();
                    let record = self.name()?;
                    if !self.records.contains_key(&record) {
                        return Err(at.error("unknown record in Erlang specification"));
                    }
                    self.require("{")?;
                    self.require("}")?;
                }
            } else if self.peek().variable() {
                if self
                    .tokens
                    .get(self.index + 1)
                    .is_some_and(|next| next.text == "::")
                {
                    self.take()?;
                    self.take()?;
                    self.spec_type_in(vars, depth + 1, unsupported)?;
                    return Ok(());
                }
                self.type_variable(vars)?;
            } else {
                self.named_type(unsupported)?;
            }
            if !self.eat("|") {
                return Ok(());
            }
        }
    }

    fn type_sequence_in(
        &mut self,
        end: &str,
        vars: &mut Variables<'a>,
        depth: usize,
        unsupported: &'static str,
    ) -> Result<usize> {
        if self.eat(end) {
            return Ok(0);
        }
        let mut count = 0;
        loop {
            self.spec_type_in(vars, depth, unsupported)?;
            count += 1;
            if self.eat(end) {
                return Ok(count);
            }
            self.require(",")?;
        }
    }

    fn spec_type(&mut self, vars: &mut Variables<'a>, depth: usize) -> Result<()> {
        self.spec_type_in(vars, depth, "unsupported Erlang type")
    }

    pub(super) fn named_type(&mut self, unsupported: &'static str) -> Result<()> {
        let site = self.peek();
        let name = self.name()?;
        if self.eat(":") {
            self.name()?;
            self.require("(")?;
            self.require(")")?;
        } else if self.eat("(") {
            if !builtin(&name) {
                self.types
                    .references
                    .entry((name, 0))
                    .or_insert((site, unsupported));
            }
            self.require(")")?;
        }
        // Without parentheses an atom is a singleton type.
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::erlang::module;

    #[test]
    fn documentation_and_nonempty_list_specs_do_not_change_functions() {
        let parse = |attributes: &str| {
            module(&format!(
                "-module(m).\n{attributes}\nf(X) -> X.\n-doc(false).\ng() -> ok."
            ))
        };
        let base = parse("").unwrap().forms;
        for attributes in [
            r#"-moduledoc("a" "b"). -doc("f"). -spec f([m:event(), ...]) -> ok."#,
            "-moduledoc(false). -doc(hidden).",
            "-doc(true). -spec f([atom()]) -> ok.",
        ] {
            assert_eq!(parse(attributes).unwrap().forms, base);
        }
        for attributes in [
            "-doc(undefined).",
            "-moduledoc(123).",
            "-doc(false). -doc(false).",
            r#"-moduledoc("a"). -moduledoc("b")."#,
            "-spec f([atom(), . . .]) -> ok.",
            "-spec f([atom(), term()]) -> ok.",
            "-spec f([atom(), ... , ...]) -> ok.",
        ] {
            assert!(parse(attributes).is_err(), "{attributes}");
        }
    }

    #[test]
    fn specifications_validate_signatures_and_types_without_changing_the_body() {
        let base = "-module(m). -record(handler,{id}). f(X)->X.\n";
        let terms = module(base).unwrap().forms;
        let bad_record = module("-module(m). -record(r,{a :: unknown()}).").unwrap_err();
        assert!(bad_record.contains("unsupported Erlang record field type"));
        let huge = format!("{base}-spec f({}) -> ok.", vec!["term()"; 256].join(","));
        assert!(
            module(&huge)
                .unwrap_err()
                .contains("undefined Erlang function f/256")
        );
        for spec in [
            "f(Id) -> ok | {error, already_exists} when Id :: telemetry:handler_id()",
            "f([telemetry:event_name()]) -> [#handler{}]",
            "f(X) -> X",
            "f(X) -> X when X :: atom(), X :: integer()",
            "f(X) -> X when A :: B, B :: A",
            "f(_) -> {ok, []}",
            "f(_Ignored) -> ok",
            "f(Arg :: iodata() | binary()) -> module() | no_return()",
        ] {
            let parsed = module(&format!("{base}-spec {spec}.")).unwrap();
            assert_eq!(parsed.forms, terms);
        }
        module("-module(m). -spec f() -> ok. f()->ok.").unwrap();
        for (spec, reason) in [
            ("f(X) -> ok", "singleton"),
            ("f(_) -> #missing{}", "unknown record"),
            ("f(atom()) -> unknown()", "unsupported"),
            ("f(atom()) -> ok. -spec f(atom()) -> ok", "duplicate"),
            ("f() -> ok", "undefined Erlang function f/0"),
            ("f(_) -> ok when A :: atom()", "singleton"),
            ("f(atom()) -> {ok,}", "expected"),
            ("f([atom()) -> ok", "expected"),
        ] {
            let error = module(&format!("{base}-spec {spec}.")).unwrap_err();
            assert!(error.contains(reason), "{spec}: {error}");
        }
        let deep = format!(
            "{base}-spec f({}ok{}) -> ok.",
            "[".repeat(140),
            "]".repeat(140)
        );
        assert!(module(&deep).unwrap_err().contains("nesting"));
    }
}

#[test]
fn local_type_declarations_check_names_and_never_generate_calls() {
    let parse = |prefix: &str| super::module(&format!("-module(t).\n{prefix}\nf(X)->X."));
    let mut baseline = parse("").unwrap().forms;
    super::clear_columns(&mut baseline);
    for declarations in [
        "-export_type([atom/0,term/0]).",
        "-doc(false). -type t() :: atom(). -doc(false).",
        "-export_type([event/0]). -type event() :: [atom(), ...]. -spec f(event()) -> event().",
        "-type callback() :: fun((event(), any()) -> ok). -type event() :: #{id := atom(), payload => binary()}.",
        "-type pair() :: {T, T}. -type tree() :: nil | {pair(), tree()}.",
        "-type result() :: fun(() -> {ok, value()} | error). -type value() :: m:value().",
        "-record(r,{id :: id()}). -type id() :: atom().",
    ] {
        let mut parsed = parse(declarations).unwrap().forms;
        super::clear_columns(&mut parsed);
        assert_eq!(parsed, baseline);
    }
    for (declaration, reason) in [
        ("g() -> ok. -export_type([]).", "attribute after function"),
        ("-type t() :: missing().", "missing/0"),
        ("-type t() :: t(). -export_type([t/1]).", "t/1"),
        ("-export_type([missing/0]).", "missing/0"),
        ("-type t() :: term(). -type t() :: term().", "duplicate"),
        ("-type t() :: X.", "singleton"),
        ("-type t() :: #{key := }.", "expected"),
        ("-type t() :: fun((integer()) ok).", "expected"),
    ] {
        let error = parse(declaration).unwrap_err();
        assert!(error.contains(reason), "{declaration}: {error}");
    }
}

#[test]
fn documentation_maps_are_metadata_not_second_descriptions() {
    for kind in ["doc", "moduledoc"] {
        let parse = |values: &[&str]| {
            let attributes = values
                .iter()
                .map(|s| format!("-{kind}({s}). "))
                .collect::<String>();
            super::module(&format!("-module(m). {attributes} f()->ok."))
        };
        let metadata = r#"#{since => "1.4.0"}"#;
        for values in [
            [r#""text""#, metadata],
            [metadata, r#""text""#],
            ["false", metadata],
            [metadata, metadata],
        ] {
            assert!(parse(&values).unwrap().attributes.is_empty());
        }
        for values in [
            &["false", metadata, "false"][..],
            &[r#"#{since := "1.4.0"}"#],
            &["#{since => call()}"],
        ] {
            assert!(parse(values).is_err(), "{values:?}");
        }
    }
}
