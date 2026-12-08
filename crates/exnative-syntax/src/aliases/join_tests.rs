//! The whole-program table and its join with expanded nodes by site.

use super::Role;
use super::join::{Kind, Node, join};
use super::rewrites::Rewrites;
use super::table::{Table, is_config_file};

const REWRITES: &str = "\
-define(integer, 'Elixir.Integer').
-define(map, 'Elixir.Map').
-define(bitwise, 'Elixir.Bitwise').
-define(process, 'Elixir.Process').
-define(
  inline(ExMod, ExFun, Arity, ErlMod, ErlFun),
  inner_inline(ex_to_erl, ExMod, ExFun, Arity) -> {ErlMod, ErlFun};
?inline(?integer, to_string, 1, erlang, integer_to_binary);
?inline(?map, get, 2, maps, get);
inner_inline(ex_to_erl, ?bitwise, '&&&', 2) -> {erlang, 'band'};
?rewrite(?process, monitor, [Arg, Opts], erlang, monitor, [process, Arg, Opts]);
";

fn program() -> Table {
    Table::build([
        (
            "lib/a.ex",
            "defmodule A do\n  def f(x), do: Integer.to_string(x)\n  def g(r), do: Enum.to_list(r)\nend\n",
        ),
        (
            "lib/b.ex",
            "defmodule B do\n  def h, do: %A.S{} && A.f(1) && :lists.max([1])\nend\n",
        ),
        (
            "config/config.exs",
            "import Config\nconfig :app, A, pubsub_server: B\n",
        ),
    ])
}

/// The node an exchange would hold at the site of `module`'s `role` fact.
fn node_at(table: &Table, module: &str, role: Role, written: bool) -> Node {
    let fact = table.modules[module]
        .iter()
        .find(|fact| fact.role == role)
        .expect("a fact of that role");
    let (line, column) = fact.site.expect("a site");
    Node {
        kind: if role == Role::Struct {
            Kind::Struct
        } else {
            Kind::Call
        },
        module: module.trim_start_matches("Elixir.").to_owned(),
        name: String::new(),
        arity: 0,
        file: fact.file,
        line,
        column,
        written,
    }
}

#[test]
fn gathers_each_module_across_files() {
    let table = program();
    assert!(table.failures.is_empty(), "{:?}", table.failures);
    let roles = |module: &str| -> Vec<(usize, Role)> {
        table.modules[module]
            .iter()
            .map(|f| (f.file, f.role.clone()))
            .collect()
    };
    assert_eq!(
        roles("Elixir.A"),
        [
            (0, Role::Definition),
            (1, Role::Call),
            (2, Role::Config(vec!["app".into()]))
        ]
    );
    assert_eq!(roles("Elixir.A.S"), [(1, Role::Struct)]);
    assert_eq!(
        roles("Elixir.B"),
        [
            (1, Role::Definition),
            (
                2,
                Role::Config(vec![
                    "app".into(),
                    "Elixir.A".into(),
                    "pubsub_server".into()
                ])
            )
        ]
    );
    // A remote call's site is its function name.
    let to_string = &table.modules["Elixir.Integer"][0];
    assert_eq!(
        (to_string.line, to_string.column, to_string.site),
        (2, 17, Some((2, 25)))
    );
}

#[test]
fn recognizes_configuration_files_by_mix_convention() {
    assert!(is_config_file("config/runtime.exs"));
    assert!(is_config_file("/app/config/config.exs"));
    assert!(!is_config_file("config/helper.ex"));
    assert!(!is_config_file("lib/config.exs"));
    let table = Table::build([("lib/x.ex", "defmodule X do\n  def f, do: (\nend\n")]);
    assert_eq!(table.failures.len(), 1);
}

#[test]
fn reads_the_inline_rewrites() {
    let rewrites = Rewrites::parse(REWRITES).expect("rewrites");
    assert_eq!(rewrites.len(), 4);
    assert!(
        rewrites
            .find("Elixir.Bitwise", "erlang", "band", 2)
            .is_some()
    );
    // A rewrite's Erlang call takes the arguments its last list names.
    assert!(
        rewrites
            .find("Elixir.Process", "erlang", "monitor", 3)
            .is_some()
    );
    assert!(
        rewrites
            .find("Elixir.Process", "erlang", "monitor", 2)
            .is_none()
    );
    assert!(
        Rewrites::parse(
            "-define(float, 'Elixir.Float').\n?rewrite(?float, to_string, [A], erlang, f, A);\n"
        )
        .is_err()
    );
    assert!(Rewrites::parse("-define(map, 'Elixir.Map').\n").is_err());
    assert!(Rewrites::parse("?inline(?nothing, f, 1, erlang, f);\n").is_err());
}

#[test]
fn joins_nodes_by_site() {
    let table = program();
    let rewrites = Rewrites::parse(REWRITES).expect("rewrites");
    let mut rewritten = node_at(&table, "Elixir.Integer", Role::Call, true);
    (rewritten.module, rewritten.name, rewritten.arity) =
        ("erlang".into(), "integer_to_binary".into(), 1);
    let enum_call = node_at(&table, "Elixir.Enum", Role::Call, true);
    let generated = Node {
        module: "Range".into(),
        written: false,
        ..enum_call.clone()
    };
    let erlang = Node {
        module: "lists".into(),
        column: 99,
        ..enum_call.clone()
    };
    let nodes = [
        rewritten.clone(),
        enum_call,
        generated.clone(),
        node_at(&table, "Elixir.A.S", Role::Struct, false),
        erlang,
    ];
    let report = join(&table, &nodes, &rewrites);
    assert!(report.conflicts.is_empty(), "{:?}", report.conflicts);
    assert_eq!(
        (
            report.confirmed,
            report.rewritten,
            report.generated,
            report.without_fact
        ),
        (2, 1, 1, 1)
    );
    // `A.f(1)` met no node.
    assert_eq!(report.facts_without_node, 1);

    // Controls: without its rewrite entry, with an end position, or naming
    // another module, each disagreement is a conflict.
    let report = join(
        &table,
        &nodes,
        &Rewrites::parse("-define(map, 'Elixir.Map').\n?inline(?map, get, 2, maps, get);\n")
            .expect("one entry"),
    );
    assert_eq!(report.conflicts.len(), 1);
    let written = Node {
        written: true,
        ..generated
    };
    let report = join(&table, &[nodes[1].clone(), written], &rewrites);
    assert_eq!(report.conflicts.len(), 1);
    let other = Node {
        module: "Elixir.Other".into(),
        ..nodes[3].clone()
    };
    assert_eq!(join(&table, &[other], &rewrites).conflicts.len(), 1);
}
