//! The expander must see later struct declarations and earlier lexical scopes.

use crate::{Expansion, expand_file};
use exnative_syntax::{
    parse::{Options, string_to_quoted},
    term::Term,
};

fn expand(body: &str) -> Expansion {
    let source = format!("defmodule Point do\n{body}\nend");
    let forms = string_to_quoted(&source, "point.ex", Options::default()).unwrap();
    expand_file(&forms, "point.ex").unwrap()
}

fn types(body: &str) -> Vec<Term> {
    let Expansion::Modules { modules, .. } = expand(body) else {
        panic!("valid declaration rejected");
    };
    let Term::Tuple(info) = modules.last().unwrap().payload.as_ref().unwrap() else {
        panic!("expected debug information");
    };
    let Term::List { items, .. } = &info[2] else {
        panic!("expected specs");
    };
    items
        .iter()
        .filter_map(|item| {
            let Term::Tuple(parts) = item else { panic!() };
            if parts[2] != Term::atom("type") {
                return None;
            }
            let Term::Tuple(decl) = &parts[3] else {
                panic!()
            };
            Some(decl[1].clone())
        })
        .rev()
        .collect()
}

fn args(form: &Term) -> &[Term] {
    let Term::Tuple(parts) = form else { panic!() };
    let Term::List { items, .. } = parts.last().unwrap() else {
        panic!()
    };
    items
}

fn name(form: &Term) -> &Term {
    let Term::Tuple(parts) = form else { panic!() };
    &parts[2]
}

#[test]
fn declarations_see_only_aliases_at_their_own_site() {
    let forms = types(
        r#"
        alias First.Item
        @type first :: Item.t()
        @doc "An identity"
        @spec id(Item.t()) :: Item.t()
        def id(x), do: x
        @type again :: Item.t()
        alias Second.Item
        @type second :: Item.t()
    "#,
    );
    assert_eq!(forms.len(), 3);
    for (form, module) in forms.iter().zip(["First", "First", "Second"]) {
        assert_eq!(
            name(&args(form)[0]),
            &Term::atom(&format!("Elixir.{module}.Item"))
        );
    }
}

#[test]
fn struct_types_include_implicit_fields_and_use_the_first_duplicate() {
    let forms = types(
        "@type t :: %__MODULE__{x: integer(), x: atom()}\n@type uri :: %URI{}\ndefstruct [:x, :y]",
    );
    let point = args(&forms[0]);
    assert_eq!(point.len(), 3);
    assert_eq!(name(&args(&point[1])[0]), &Term::atom("x"));
    assert_eq!(name(&args(&point[1])[1]), &Term::atom("integer"));
    assert_eq!(name(&args(&point[2])[0]), &Term::atom("y"));
    assert_eq!(name(&args(&point[2])[1]), &Term::atom("term"));
    assert!(
        args(&forms[1])
            .iter()
            .any(|field| name(&args(field)[0]) == &Term::atom("host"))
    );
}

#[test]
fn invalid_struct_types_raise_at_the_declaration() {
    for (expr, kind, message) in [
        (
            "%Missing{}",
            "ArgumentError",
            "Missing.__struct__/1 is undefined, cannot expand struct Missing",
        ),
        (
            "%Point{bad: integer(), other: atom()}",
            "Kernel.TypespecError",
            "undefined field :bad on struct Point",
        ),
        (
            "%URI{bad: atom()}",
            "Kernel.TypespecError",
            "undefined field :bad on struct URI",
        ),
        (
            "%_{}",
            "Kernel.TypespecError",
            "unexpected expression in typespec: %_{}",
        ),
    ] {
        let Expansion::Rejected(rejection) = expand(&format!("@type t :: {expr}\ndefstruct [:x]"))
        else {
            panic!("accepted {expr}");
        };
        let raised = rejection.raised.unwrap();
        assert_eq!(raised.module, format!("Elixir.{kind}"));
        let detail = raised.detail.unwrap();
        assert_eq!(detail.line, 2);
        assert!(detail.message.unwrap().contains(message));
    }
}

#[test]
fn a_type_sees_a_later_nested_struct_without_inheriting_its_alias() {
    let body = "@type t :: %Point.Inner{}\ndefmodule Inner do\n  defstruct [:x]\nend";
    let forms = types(body);
    let fields = args(&forms[0]);
    assert_eq!(fields.len(), 2);
    assert_eq!(name(&args(&fields[1])[0]), &Term::atom("x"));
    let Expansion::Rejected(rejection) = expand(&body.replace("Point.Inner", "Inner")) else {
        panic!("nested alias leaked into the earlier type");
    };
    assert_eq!(rejection.raised.unwrap().module, "Elixir.ArgumentError");
}
