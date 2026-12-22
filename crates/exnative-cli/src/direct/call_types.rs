//! Warn about incompatible arguments without changing evaluation. In
//! particular a BadMapError may be observed by an enclosing rescue.
pub(super) mod condition;
use super::{Diagnostic, Span};
use crate::wire::Node;

// An improper cons still has a head and tail. Warn only when the
// argument cannot be a cons, even if the caller rescues the error.
fn invalid_cons(node: &Node) -> bool {
    match node {
        Node::List { items, tail } => items.is_empty() && tail.is_none(),
        Node::Tuple { .. }
        | Node::Integer { .. }
        | Node::Float { .. }
        | Node::Atom { .. }
        | Node::Binary { .. }
        | Node::Bitstring { .. }
        | Node::Map { .. } => true,
        Node::Call {
            module: Some(module),
            name,
            args,
        } if module == "erlang" && name == "tl" => {
            matches!(args.as_slice(), [arg] if matches!(&arg.node,
                Node::List {items, tail: None} if items.len() == 1))
        }
        _ => false,
    }
}

fn incompatible(callee: &str, expected: &str, span: &Span) -> Diagnostic {
    let mut warning = Diagnostic::error(
        "EXN-SOURCE",
        format!("incompatible types given to {callee}: expected {expected}"),
    )
    .at(span);
    warning.severity = "warning".into();
    warning
}

// A single positive guard must succeed on every entry to this body.
// Disjunctions, negative tests and alternative guards do not prove it.
pub(super) fn list_guard(guards: &[crate::wire::Expr]) -> Option<u32> {
    let [guard] = guards else { return None };
    let Node::Call {
        module: Some(owner),
        name,
        args,
    } = &guard.node
    else {
        return None;
    };
    let [arg] = args.as_slice() else { return None };
    let Node::Variable { version } = arg.node else {
        return None;
    };
    (owner == "erlang" && name == "is_list").then_some(version)
}

pub(super) fn argument(
    owner: &str,
    call: &Node,
    span: &Span,
    refs: &super::Lowering,
) -> Option<Diagnostic> {
    let Node::Call { name, args, .. } = call else {
        return None;
    };
    let (map, callee) = match (owner, name.as_str(), args.as_slice()) {
        ("erlang" | "Elixir.Kernel", op @ ("hd" | "tl"), [arg]) => {
            return invalid_cons(&arg.node).then(|| {
                incompatible(
                    if op == "hd" {
                        "Kernel.hd/1"
                    } else {
                        "Kernel.tl/1"
                    },
                    "a non-empty list",
                    span,
                )
            });
        }
        ("Elixir.Map", "fetch!", [map, _]) => (map, "Map.fetch!/2"),
        ("Elixir.Map", "fetch", [map, _]) => (map, "Map.fetch/2"),
        ("Elixir.Map", "get", [map, _]) => (map, "Map.get/2"),
        ("Elixir.Map", "get", [map, _, _]) => (map, "Map.get/3"),
        ("Elixir.Map", "put", [map, _, _]) => (map, "Map.put/3"),
        ("Elixir.Map", "has_key?", [map, _]) => (map, "Map.has_key?/2"),
        ("maps", "keys", [map]) => (map, "Map.keys/1"),
        ("maps", "values", [map]) => (map, "Map.values/1"),
        ("Elixir.Map", "delete", [map, _]) => (map, "Map.delete/2"),
        ("erlang" | "Elixir.Kernel", "map_size", [map]) => (map, "Kernel.map_size/1"),
        ("erlang", "map_get", [_, map]) => (map, ":erlang.map_get/2"),
        ("maps", "get", [_, map]) => (map, ":maps.get/2"),
        _ => return None,
    };
    // Versions distinguish each rebinding. Keep the runtime call and
    // its BadMapError even when the surrounding function rescues it.
    if let Node::Variable { version } = map.node
        && (refs.guarded_list == Some(version)
            || matches!(
                refs.literals.get(&version).map(|binding| &binding.value),
                Some(exnative_eval::Value::List { .. })
            ))
    {
        return Some(incompatible(callee, "a map", span));
    }
    if !matches!(
        map.node,
        Node::List { .. }
            | Node::Tuple { .. }
            | Node::Integer { .. }
            | Node::Float { .. }
            | Node::Atom { .. }
            | Node::Binary { .. }
            | Node::Bitstring { .. }
    ) {
        return None;
    }
    Some(incompatible(callee, "a map", span))
}

#[test]
fn map_calls_check_the_container_in_source_order() {
    let source = r#"defmodule Lookup do
  def main(input) do
    Map.fetch!([a: 1], :a)
    :erlang.map_get(:a, {1, 2})
    :maps.get(:a, :wrong)
    Map.fetch!(input, :a)
    :maps.get(:a, %{a: 1})
    Map.fetch!(%{a: 1}, [:key])
  end
end"#;
    let program = super::lower("lookup.ex", source, Some(Default::default())).unwrap();
    let sites: Vec<_> = program
        .warnings
        .iter()
        .filter(|w| w.code == "EXN-SOURCE")
        .map(|w| {
            let span = w.span.as_ref().unwrap();
            (span.line, span.column, w.message.as_str())
        })
        .collect();
    assert_eq!(
        sites,
        [
            (
                3,
                9,
                "incompatible types given to Map.fetch!/2: expected a map"
            ),
            (
                4,
                13,
                "incompatible types given to :erlang.map_get/2: expected a map"
            ),
            (
                5,
                11,
                "incompatible types given to :maps.get/2: expected a map"
            ),
        ]
    );
}

#[test]
fn map_warning_distinguishes_library_exports_from_source_overrides() {
    // Model both export origins at the lookup site without depending
    // on the bundled library's separate module redefinition warning.
    let file = "lookup.ex";
    let (forms, _) = super::parse(
        file,
        "defmodule Example do
      def fetch!(items, _key), do: items
    end",
    )
    .unwrap();
    let exnative_expander::Expansion::Modules { mut modules, .. } =
        super::expand_file_from(&forms, file, std::path::Path::new("."), Default::default())
            .unwrap()
    else {
        panic!("valid module rejected");
    };
    let mut module = modules.pop().unwrap();
    module.name = "Elixir.Map".into();
    let source = "defmodule Lookup do
      def main, do: Map.fetch!([a: 1], :a)
    end";
    let mut exports = super::exports::Exports::default();
    exports.record_library(&module);
    let warnings = |exports| {
        let program = super::lower(file, source, Some((Default::default(), exports))).unwrap();
        program
            .warnings
            .iter()
            .filter(|w| w.code == "EXN-SOURCE")
            .count()
    };
    assert_eq!(warnings(exports.clone()), 1);
    exports.record(&module);
    assert_eq!(warnings(exports), 0);
}

#[test]
fn map_warnings_match_public_calls_and_argument_positions() {
    let source = r#"defmodule CheckMaps do
  def main, do: 42
  def get, do: Map.get([a: 1], :a)
  def default, do: Map.get(:bad, :a, 1)
  def put, do: Map.put({1, 2}, :a, 1)
  def fetch, do: Map.fetch("bad", :key)
  def fetch_bang, do: Map.fetch!([a: 1], :a)
  def has, do: Map.has_key?([a: 1], :a)
  def keys, do: Map.keys(:bad)
  def values, do: Map.values(3)
  def drop, do: Map.delete(99, :key)
  def size, do: map_size(123)
  def erlang, do: :erlang.map_size(:wrong)
  def valid, do: Map.get(%{key: 1}, :key, nil)
  def unknown(m), do: Map.put(m, [key: 1], :value)
  def keys_as_data, do: Map.has_key?(%{}, [a: 1])
end"#;
    let program = super::lower("maps.ex", source, Some(Default::default())).unwrap();
    let mut calls: Vec<_> = program
        .warnings
        .iter()
        .filter(|w| w.code == "EXN-SOURCE")
        .map(|w| {
            let span = w.span.as_ref().unwrap();
            let name = w
                .message
                .strip_prefix("incompatible types given to ")
                .unwrap()
                .strip_suffix(": expected a map")
                .unwrap();
            (span.line, span.column, name)
        })
        .collect();
    calls.sort_unstable();
    assert_eq!(
        calls,
        [
            (3, 20, "Map.get/2"),
            (4, 24, "Map.get/3"),
            (5, 20, "Map.put/3"),
            (6, 22, "Map.fetch/2"),
            (7, 27, "Map.fetch!/2"),
            (8, 20, "Map.has_key?/2"),
            (9, 21, "Map.keys/1"),
            (10, 23, "Map.values/1"),
            (11, 21, "Map.delete/2"),
            (12, 17, "Kernel.map_size/1"),
            (13, 27, "Kernel.map_size/1"),
        ]
    );
}

#[test]
fn list_access_checks_definite_errors_at_the_operation() {
    let source = r#"defmodule Lists do
  def a, do: hd([])
  def b, do: tl([])
  def c, do: hd(:atom)
  def d, do: :erlang.tl({:tag, []})
  def e, do: hd(5)
  def f, do: tl(%{field: 3})
  def g, do: hd([:safe])
  def h, do: tl([:a | :b])
  def i(v), do: hd(v)
  def j, do: hd(tl([:only]))
  def k, do: hd(tl(tl([1,2,3])))
  def l, do: List.first([])
end"#;
    let program = super::lower("heads.ex", source, Some(Default::default())).unwrap();
    let mut warnings: Vec<_> = program
        .warnings
        .iter()
        .filter(|w| w.code == "EXN-SOURCE")
        .map(|w| {
            let span = w.span.as_ref().unwrap();
            (span.line, span.column, w.message.as_str())
        })
        .collect();
    // Definitions are lowered in reverse order. Compare source sites
    // across functions in file order, including every diagnostic.
    warnings.sort_unstable();
    let hd = "incompatible types given to Kernel.hd/1: expected a non-empty list";
    let tl = "incompatible types given to Kernel.tl/1: expected a non-empty list";
    assert_eq!(
        warnings,
        [
            (2, 14, hd),
            (3, 14, tl),
            (4, 14, hd),
            (5, 22, tl),
            (6, 14, hd),
            (7, 14, tl),
            (11, 14, hd)
        ]
    );
}

#[test]
fn list_arguments_follow_a_binding_or_required_guard_only() {
    let source = r#"defmodule TypedInputs do
  def assigned do
    value = [a: 1]
    Map.fetch!(value, :a)
  end
  def guarded(value) when is_list(value), do: Map.fetch!(value, :a)
  def unknown(value), do: Map.fetch!(value, :a)
  def mixed(value) when is_list(value) or is_map(value), do: Map.fetch!(value, :a)
  def rebound(value) when is_list(value) do
    value = %{a: value}
    Map.fetch!(value, :a)
  end
end"#;
    let p = super::lower("types.ex", source, Some(Default::default())).unwrap();
    let lines: Vec<_> = p
        .warnings
        .iter()
        .filter(|w| w.message == "incompatible types given to Map.fetch!/2: expected a map")
        .map(|w| {
            let span = w.span.as_ref().unwrap();
            (span.line, span.column)
        })
        .collect();
    // The expander emits definitions in reverse source order.
    assert_eq!(lines, [(6, 51), (4, 9)]);
}
