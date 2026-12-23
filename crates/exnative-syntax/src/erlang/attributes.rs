//! Literal attribute arguments are data. Parsing them as expressions
//! would allow calls, variable bindings or operators that OTP rejects.
use super::{Parser, Result, Signature, Term, Token};

impl<'a> Parser<'a> {
    // These options have no runtime effect. Validate every named function,
    // including unreachable ones. Do not discard other compiler options,
    // such as parse transforms, which can change the program.
    pub(super) fn file_attribute(&mut self) -> Result<()> {
        self.require("(")?;
        let path = self.take()?;
        if !path.text.starts_with('"') {
            return Err(path.error("expected Erlang filename string in -file attribute"));
        }
        self.require(",")?;
        let line = self.take()?;
        if line.text.is_empty() || !line.text.bytes().all(|b| b.is_ascii_digit()) {
            return Err(line.error("expected Erlang line number in -file attribute"));
        }
        self.require(")")?;
        self.require(".")
    }

    pub(super) fn function_attribute(
        &mut self,
        attribute: Token<'a>,
        attributes: &mut Vec<(String, Term)>,
    ) -> Result<()> {
        let is_compile = match attribute.text {
            "spec" => return self.specification(),
            "type" => return self.type_declaration(),
            "export_type" if self.definitions.is_empty() => return self.type_exports(),
            "doc" | "moduledoc" => return self.documentation(attribute),
            "file" => return self.file_attribute(),
            "compile" => true,
            "dialyzer" => false,
            _ => return Err(attribute.error("unsupported Erlang attribute after function")),
        };
        self.require("(")?;
        let data = self.one_or_list(|parser| {
            if is_compile
                && let Some(flag) = parser.peek().atom()
                && matches!(
                    flag,
                    "compressed"
                        | "verbose"
                        | "report_warnings"
                        | "warn_unused_vars"
                        | "nowarn_unused_vars"
                        | "nowarn_unused_function"
                        | "nowarn_shadow_vars"
                        | "nowarn_deprecated_function"
                        | "inline"
                )
            {
                parser.take()?;
                return Ok(Term::atom(flag));
            }
            if !parser.eat("{") {
                return Err(parser
                    .peek()
                    .error(format!("unsupported Erlang {} attribute", attribute.text)));
            }
            let option = if is_compile {
                if parser.eat("inline") {
                    "inline"
                } else if parser.eat("nowarn_unused_function") {
                    "nowarn_unused_function"
                } else {
                    return Err(parser
                        .peek()
                        .error(format!("unsupported Erlang {} attribute", attribute.text)));
                }
            } else if parser.eat("nowarn_function") {
                "nowarn_function"
            } else {
                return Err(parser
                    .peek()
                    .error(format!("unsupported Erlang {} attribute", attribute.text)));
            };
            parser.require(",")?;
            let targets = parser.one_or_list(|parser| {
                let at = parser.peek();
                let tuple = parser.eat("{");
                let signature = parser.signature(if tuple { "," } else { "/" })?;
                if tuple {
                    parser.require("}")?;
                }
                let value = Term::tuple(vec![
                    Term::atom(&signature.0),
                    Term::int(signature.1 as i64),
                ]);
                parser.calls.entry(signature).or_insert(at);
                Ok(value)
            })?;
            parser.require("}")?;
            Ok(Term::tuple(vec![Term::atom(option), targets]))
        })?;
        if attribute.text == "dialyzer" {
            attributes.push((attribute.text.to_owned(), attribute_list(data)));
        }
        self.require(")")?;
        self.require(".")
    }

    fn one_or_list(&mut self, mut item: impl FnMut(&mut Self) -> Result<Term>) -> Result<Term> {
        if !self.eat("[") {
            return item(self);
        }
        let mut items = Vec::new();
        if !self.eat("]") {
            loop {
                items.push(item(self)?);
                if self.eat("]") {
                    break;
                }
                self.require(",")?;
            }
        }
        Ok(Term::list(items))
    }

    pub(super) fn signature(&mut self, separator: &str) -> Result<Signature> {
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
    pub(super) fn attribute_value(&mut self) -> Result<Term> {
        Ok(attribute_list(self.attribute_literal(0)?))
    }

    fn attribute_literal(&mut self, depth: usize) -> Result<Term> {
        if depth >= 128 {
            return Err(self.peek().error("Erlang attribute nesting limit"));
        }
        let token = self.take()?;
        match token.text {
            "#" => {
                self.require("{")?;
                let mut entries = Vec::new();
                if !self.eat("}") {
                    loop {
                        let key = self.attribute_literal(depth + 1)?;
                        self.require("=>")?;
                        let value = self.attribute_literal(depth + 1)?;
                        entries.push((key, value));
                        if self.eat("}") {
                            break;
                        }
                        self.require(",")?;
                    }
                }
                Ok(Term::Map(entries))
            }
            "+" | "-" => {
                let digits = self.take()?;
                if !digits.text.starts_with(|c: char| c.is_ascii_digit()) {
                    return Err(digits.error("expected Erlang integer"));
                }
                let value = self.number(digits)?;
                match value {
                    Term::Integer(crate::term::Integer::Small(n)) if token.text == "-" => {
                        Ok(Term::int(-n))
                    }
                    _ => Ok(value),
                }
            }
            text if text.starts_with('$') => self.char_literal(token),
            "[" | "{" => {
                let close = if token.text == "[" { "]" } else { "}" };
                let mut items = Vec::new();
                if !self.eat(close) {
                    loop {
                        items.push(self.attribute_literal(depth + 1)?);
                        if self.eat(close) {
                            break;
                        }
                        self.require(",")?;
                    }
                }
                Ok(if close == "]" {
                    Term::list(items)
                } else {
                    Term::tuple(items)
                })
            }
            text if text.starts_with('"') => self.string(token),
            text if text.starts_with(|c: char| c.is_ascii_digit()) => self.number(token),
            _ => token
                .atom()
                .map(Term::atom)
                .ok_or_else(|| token.error("expected a literal Erlang attribute")),
        }
    }
}

// module_info wraps scalar arguments but leaves lists intact.
fn attribute_list(value: Term) -> Term {
    match value {
        Term::List { .. } => value,
        _ => Term::list(vec![value]),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{module, module_with_headers};
    use super::Term;

    #[test]
    fn import_lib_never_opens_a_header_or_adds_code() {
        let m = module_with_headers(
            r#"-module(m). -import_lib("a" "b"). -vsn(42). -import_lib([]).
f() -> ok."#,
            None,
            |_, _, _| panic!("attribute opened a file"),
        )
        .unwrap();
        assert_eq!(m.forms, module("-module(m).\nf() -> ok.").unwrap().forms);
        assert_eq!(
            m.attributes,
            vec![
                (
                    "import_lib".into(),
                    Term::list(vec![Term::int(97), Term::int(98)])
                ),
                ("vsn".into(), Term::list(vec![Term::int(42)])),
                ("import_lib".into(), Term::list(vec![])),
            ]
        );
    }

    #[test]
    fn scalar_and_list_attributes_keep_their_source_order() {
        let m = module("-module(m). -behavior(a). -vsn([2,3]). -behaviour(b). -import_lib(false).")
            .unwrap();
        let one = |s| Term::list(vec![Term::atom(s)]);
        assert_eq!(
            m.attributes,
            vec![
                ("behavior".into(), one("a")),
                ("vsn".into(), Term::list(vec![Term::int(2), Term::int(3)])),
                ("behaviour".into(), one("b")),
                ("import_lib".into(), one("false")),
            ]
        );
        for bad in [
            "-import_lib(foo,bar).",
            "-vsn(1+2).",
            "-import_lib(read()).",
            "-import_lib(X).",
            "-import_lib([x,]).",
            "-unknown(ok).",
            "f()->ok. -import_lib(a).",
        ] {
            assert!(module(&format!("-module(m). {bad}")).is_err(), "{bad}");
        }
    }
}

#[test]
fn keep_dialyzer_data_but_omit_compiler_options() {
    let parsed = super::module("-module(m). -compile({inline,[f/0]}). -dialyzer({nowarn_function,f/0}). f()->ok. -dialyzer([{nowarn_function,[{f,0}]}]).").unwrap();
    let sig = Term::tuple(vec![Term::atom("f"), Term::int(0)]);
    let option = |value| {
        (
            "dialyzer".to_owned(),
            Term::keywords(vec![("nowarn_function", value)]),
        )
    };
    assert_eq!(
        parsed.attributes,
        vec![option(sig.clone()), option(Term::list(vec![sig]))]
    );
}

#[test]
fn literal_versions_are_inert_terms() {
    let m = super::module("-module(m). -define(V, {1,-2,$a}). -vsn(?V). -vsn({+1,2}).").unwrap();
    let version = |items| ("vsn".into(), Term::list(vec![Term::tuple(items)]));
    assert_eq!(
        m.attributes,
        vec![
            version(vec![Term::int(1), Term::int(-2), Term::int(97)]),
            version(vec![Term::int(1), Term::int(2)])
        ]
    );
}

#[test]
fn file_author_and_benign_compile_attributes_are_accepted() {
    let source = r#"
-file("src/parser.yrl", 0).
-module(m).
-author("benoitc").
-compile(compressed).
-compile([verbose, report_warnings, warn_unused_vars]).
-file("src/parser.erl", 10).
-compile({nowarn_unused_function, helper/0}).
helper() -> ok.
"#;
    let parsed = super::module(source).unwrap();
    assert_eq!(parsed.name, "m");
    assert_eq!(parsed.attributes.len(), 1);
    assert_eq!(parsed.attributes[0].0, "author");

    for rejected in [
        "-module(m). -compile(export_all). f() -> ok.",
        "-module(m). -compile({parse_transform, foo}). f() -> ok.",
        "-module(m). -compile({nowarn_unused_function, missing/0}). f() -> ok.",
    ] {
        assert!(super::module(rejected).is_err(), "{rejected}");
    }
}
