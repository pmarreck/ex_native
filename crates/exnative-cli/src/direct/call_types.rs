//! Warn about incompatible arguments without changing evaluation. In
//! particular a BadMapError may be observed by an enclosing rescue.
pub(super) mod condition;
use super::{Diagnostic, Span};
use crate::wire::Node;

pub(super) fn map_argument(owner: &str, call: &Node, span: &Span) -> Option<Diagnostic> {
    let Node::Call { name, args, .. } = call else {
        return None;
    };
    let (map, callee) = match (owner, name.as_str(), args.as_slice()) {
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
    // A variable or call may still produce a map. Only diagnose
    // constructors whose result cannot be a map on any path.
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
    let mut warning = Diagnostic::error(
        "EXN-SOURCE",
        format!("incompatible types given to {callee}: expected a map"),
    )
    .at(span);
    warning.severity = "warning".into();
    Some(warning)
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
