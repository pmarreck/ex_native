//! Warn about incompatible arguments without changing evaluation. In
//! particular a BadMapError may be observed by an enclosing rescue.
use super::{Diagnostic, Span};
use crate::wire::Node;

pub(super) fn map_argument(owner: &str, call: &Node, span: &Span) -> Option<Diagnostic> {
    let Node::Call { name, args, .. } = call else {
        return None;
    };
    let (map, callee) = match (owner, name.as_str(), args.as_slice()) {
        ("Elixir.Map", "fetch!", [map, _]) => (map, "Map.fetch!/2"),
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
