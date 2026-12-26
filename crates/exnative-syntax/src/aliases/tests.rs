use super::*;
use crate::parse::{Options, string_to_quoted};

/// Each reference as (line, column, module), with `~` before a module that
/// rests on the `use` assumption and `t:` before one in a typespec.
fn traced(source: &str) -> Vec<(usize, usize, String)> {
    let options = Options {
        columns: true,
        token_metadata: false,
    };
    let tree = string_to_quoted(source, "nofile", options).unwrap();
    references(&tree)
        .into_iter()
        .filter(|r| r.role.traced())
        .map(|r| {
            let module = r.module.unwrap_or_else(|reason| format!("? {reason}"));
            let marks = match (r.typespec, r.assumed) {
                (true, true) => "t:~",
                (true, false) => "t:",
                (false, true) => "~",
                (false, false) => "",
            };
            (r.line, r.column, format!("{marks}{module}"))
        })
        .collect()
}

#[test]
fn resolves_nested_modules_and_lexical_directives() {
    let source = "defmodule Outer do\n  defmodule Inner.Deep do\n    def f, do: :ok\n  end\n  alias String.Chars, as: SC\n  def g do\n    alias Map.Thing\n    Thing.x()\n    if true do\n      alias List.Other\n      Other.y()\n    end\n    Other.z()\n    Inner.Deep.f()\n    __MODULE__.Inner.Deep.f()\n    SC.to_string(1)\n  end\n  def h, do: Thing.w()\n  defmacro m do\n    quote do\n      Inner.Deep.f()\n    end\n  end\nend\n";
    assert_eq!(
        traced(source),
        vec![
            (8, 5, "Elixir.Map.Thing".into()),
            (11, 7, "Elixir.List.Other".into()),
            (13, 5, "Elixir.Other".into()),
            (14, 5, "Elixir.Outer.Inner.Deep".into()),
            (15, 15, "Elixir.Outer.Inner.Deep".into()),
            (16, 5, "Elixir.String.Chars".into()),
            (18, 14, "Elixir.Thing".into()),
        ]
    );
}

#[test]
fn resolves_multi_aliases_module_aliases_structs_and_require_as() {
    let source = "defmodule Outer.Mod do\n  alias __MODULE__\n  alias __MODULE__.Sub, as: S\n  require Integer, as: Int\n  @behaviour GenServer\n  alias Foo.{Bar.Baz, Qux}\n  def f(%Outer.Mod{} = m) do\n    Mod.g()\n    S.h()\n    Int.is_odd(1)\n    Baz.i()\n    %Mod{a: Elixir.Some}\n    Qux.j()\n    fn -> alias Inside.Fn; Fn.k() end\n    Fn.l()\n  end\nend\n";
    assert_eq!(
        traced(source),
        vec![
            (5, 14, "Elixir.GenServer".into()),
            (7, 10, "Elixir.Outer.Mod".into()),
            (8, 5, "Elixir.Outer.Mod".into()),
            (9, 5, "Elixir.Outer.Mod.Sub".into()),
            (10, 5, "Elixir.Integer".into()),
            (11, 5, "Elixir.Foo.Bar.Baz".into()),
            (12, 6, "Elixir.Outer.Mod".into()),
            (12, 13, "Elixir.Some".into()),
            (13, 5, "Elixir.Foo.Qux".into()),
            (14, 28, "Elixir.Inside.Fn".into()),
            (15, 5, "Elixir.Fn".into()),
        ]
    );
}

#[test]
fn resolves_after_use_as_if_it_set_up_no_alias() {
    // The used module is itself a reference; what follows rests on the
    // assumption, as does an alias whose target rests on it.
    let source =
        "defmodule A do\n  use B\n  C.f()\n  alias C.D\n  D.g()\n  alias Elixir.E\n  E.h()\nend\n";
    assert_eq!(
        traced(source),
        vec![
            (2, 7, "Elixir.B".into()),
            (3, 3, "~Elixir.C".into()),
            (5, 3, "~Elixir.C.D".into()),
            (7, 3, "Elixir.E".into()),
        ]
    );
}

#[test]
fn nests_protocols_and_names_implementations() {
    // A nested protocol aliases its first segment like a nested module; an
    // implementation is Protocol.Type, with the current module by default.
    // Elixir positions `__MODULE__.Z` at its dot.
    let source = "defmodule F do\n  defprotocol P do\n    def s(x)\n  end\n  def run(x), do: P.s(x)\n  defimpl P, for: List do\n    def s(_), do: __MODULE__.Z\n  end\n  defimpl Inspect do\n    def i, do: __MODULE__.Y\n  end\nend\n";
    assert_eq!(
        traced(source),
        vec![
            (5, 19, "Elixir.F.P".into()),
            (6, 11, "Elixir.F.P".into()),
            (6, 19, "Elixir.List".into()),
            (7, 29, "Elixir.F.P.List.Z".into()),
            (9, 11, "Elixir.Inspect".into()),
            (10, 26, "Elixir.Inspect.F.Y".into()),
        ]
    );
}

#[test]
fn marks_references_in_typespecs() {
    let source = "defmodule G do\n  @type t :: String.t()\n  @spec f(Map.t()) :: :ok\n  def f(_), do: Enum.a()\nend\n";
    assert_eq!(
        traced(source),
        vec![
            (2, 14, "t:Elixir.String".into()),
            (3, 11, "t:Elixir.Map".into()),
            (4, 17, "Elixir.Enum".into()),
        ]
    );
}

#[test]
fn reads_bind_quoted_values_where_the_quote_is_written() {
    // `bind_quoted:` also leaves `unquote` literal, as `unquote: false` does.
    let source = "defmodule H do\n  defmacro m(x) do\n    quote bind_quoted: [y: Macro.escape(x)], location: :keep do\n      Kernel.k(y, unquote(Enum.e()))\n    end\n  end\nend\n";
    assert_eq!(traced(source), vec![(3, 28, "Elixir.Macro".into())]);
}

#[test]
fn reads_unquote_arguments_unless_quote_disables_unquote() {
    let source = "defmodule I do\n  def a(x), do: quote(do: Kernel.k(unquote(Enum.e(x))))\n  def b(x), do: quote(unquote: false, do: Kernel.k(unquote(List.l(x))))\nend\n";
    assert_eq!(traced(source), vec![(2, 44, "Elixir.Enum".into())]);
}

/// Each reference as (line, column, role, module).
fn roles(source: &str, config: bool) -> Vec<(usize, usize, Role, String)> {
    let options = Options {
        columns: true,
        token_metadata: false,
    };
    let tree = string_to_quoted(source, "nofile", options).unwrap();
    let found = if config {
        config_references(&tree)
    } else {
        references(&tree)
    };
    found
        .into_iter()
        .map(|r| (r.line, r.column, r.role, r.module.unwrap_or_default()))
        .collect()
}

#[test]
fn records_how_each_alias_is_used() {
    let source = "defmodule App.Worker do\n  use GenServer\n  alias App.Repo\n  import Bitwise\n  @behaviour App.Behaviour\n  def start, do: GenServer.start_link(__MODULE__, %App.State{}, name: App.Name)\n  def via, do: {:via, Registry, {App.Registry, 1}}\n  def global, do: {:global, App.Global}\n  def value, do: Repo\nend\n";
    let found = roles(source, false);
    let expect = |line, column, role: Role, module: &str| (line, column, role, module.to_owned());
    assert_eq!(
        found,
        vec![
            expect(1, 11, Role::Definition, "Elixir.App.Worker"),
            expect(2, 7, Role::Use, "Elixir.GenServer"),
            expect(3, 9, Role::Directive, "Elixir.App.Repo"),
            expect(4, 10, Role::Directive, "Elixir.Bitwise"),
            expect(5, 14, Role::Behaviour, "Elixir.App.Behaviour"),
            expect(6, 18, Role::Call, "Elixir.GenServer"),
            expect(6, 52, Role::Struct, "Elixir.App.State"),
            expect(6, 71, Role::Name, "Elixir.App.Name"),
            expect(7, 23, Role::Value, "Elixir.Registry"),
            expect(7, 34, Role::Name, "Elixir.App.Registry"),
            expect(8, 29, Role::Name, "Elixir.App.Global"),
            expect(9, 18, Role::Value, "Elixir.App.Repo"),
        ]
    );
}

#[test]
fn records_configuration_key_paths() {
    let source = "import Config\nconfig :app, App.Endpoint, pubsub_server: App.PubSub, render: [layout: {App.Layouts, :app}]\nconfig :app, ecto_repos: [App.Repo]\nconfig :app, :handler, App.Handler\n";
    let path = |keys: &[&str]| Role::Config(keys.iter().map(|key| (*key).to_owned()).collect());
    let found = roles(source, true);
    assert_eq!(
        found,
        vec![
            (1, 8, Role::Directive, "Elixir.Config".to_owned()),
            (2, 14, path(&["app"]), "Elixir.App.Endpoint".to_owned()),
            (
                2,
                43,
                path(&["app", "Elixir.App.Endpoint", "pubsub_server"]),
                "Elixir.App.PubSub".to_owned()
            ),
            (
                2,
                73,
                path(&["app", "Elixir.App.Endpoint", "render", "layout"]),
                "Elixir.App.Layouts".to_owned()
            ),
            (
                3,
                27,
                path(&["app", "ecto_repos"]),
                "Elixir.App.Repo".to_owned()
            ),
            (
                4,
                24,
                path(&["app", "handler"]),
                "Elixir.App.Handler".to_owned()
            ),
        ]
    );
}

#[test]
fn records_import_targets_as_directives_only() {
    let source = "defmodule J do\n  import Postgrex.{Messages, BinaryUtils}\n  import Bitwise, only: [band: 2]\nend\n";
    assert_eq!(
        roles(source, false),
        vec![
            (1, 11, Role::Definition, "Elixir.J".to_owned()),
            (
                2,
                20,
                Role::Directive,
                "Elixir.Postgrex.Messages".to_owned()
            ),
            (
                2,
                30,
                Role::Directive,
                "Elixir.Postgrex.BinaryUtils".to_owned()
            ),
            (3, 10, Role::Directive, "Elixir.Bitwise".to_owned()),
        ]
    );
}

#[test]
fn records_derived_listed_and_atom_named_definitions() {
    let source = "defmodule K do\n  @derive [Inspect, {Jason.Encoder, only: [:a]}]\n  defstruct [:a]\n  defimpl String.Chars, for: [Date, Time] do\n    def to_string(_), do: \"\"\n  end\nend\ndefmodule :atom_named do\nend\n";
    let definitions: Vec<_> = roles(source, false)
        .into_iter()
        .filter(|(_, _, role, _)| *role == Role::Definition)
        .map(|(line, _, _, module)| (line, module))
        .collect();
    assert_eq!(
        definitions,
        vec![
            (1, "Elixir.K".to_owned()),
            (3, "Elixir.Inspect.K".to_owned()),
            (3, "Elixir.Jason.Encoder.K".to_owned()),
            (4, "Elixir.String.Chars.Date".to_owned()),
            (4, "Elixir.String.Chars.Time".to_owned()),
            (8, "atom_named".to_owned()),
        ]
    );
}

#[test]
fn an_exception_takes_the_pending_derives_as_a_struct_does() {
    let source = "defmodule E do\n  @derive {Inspect, only: []}\n  defexception [:a]\n  defmodule F do\n    defexception [:b]\n  end\nend\n";
    let definitions: Vec<_> = roles(source, false)
        .into_iter()
        .filter(|(_, _, role, _)| *role == Role::Definition)
        .map(|(line, column, _, module)| (line, column, module))
        .collect();
    assert_eq!(
        definitions,
        vec![
            (1, 11, "Elixir.E".to_owned()),
            (3, 3, "Elixir.Inspect.E".to_owned()),
            (4, 13, "Elixir.E.F".to_owned()),
        ]
    );
}

#[test]
fn with_clauses_feed_do_but_not_else_or_the_next_expression() {
    let source = r#"alias Outer.Value, as: Selected
with alias(Clause.Value, as: Selected),
     :ok <- x,
     first = Selected do
  alias Inner.Value, as: Selected
  {first, Selected}
else
  _ -> Selected
end
Selected
"#;
    assert_eq!(
        traced(source),
        vec![
            (4, 14, "Elixir.Clause.Value".into()),
            (6, 11, "Elixir.Inner.Value".into()),
            (8, 8, "Elixir.Outer.Value".into()),
            (10, 1, "Elixir.Outer.Value".into()),
        ]
    );
}

#[test]
fn conditional_branches_do_not_share_aliases() {
    let source = r#"alias Outer.Value, as: Selected
if x do
  alias Inner.Value, as: Selected
  Selected
else
  Selected
end
Selected
"#;
    assert_eq!(
        traced(source),
        vec![
            (4, 3, "Elixir.Inner.Value".into()),
            (6, 3, "Elixir.Outer.Value".into()),
            (8, 1, "Elixir.Outer.Value".into()),
        ]
    );
}

#[test]
fn conditional_settings_keep_their_path_only_on_results() {
    let settings = "config :app, handler: if(Flag, do: Left, else: Right)";
    let found: Vec<_> = roles(settings, true)
        .into_iter()
        .map(|(_, _, role, name)| (role, name))
        .collect();
    let handler = Role::Config(vec!["app".to_owned(), "handler".to_owned()]);
    assert_eq!(
        found,
        vec![
            (Role::Value, "Elixir.Flag".into()),
            (handler.clone(), "Elixir.Left".into()),
            (handler, "Elixir.Right".into()),
        ]
    );
}

#[test]
fn quote_context_and_dotted_escapes_keep_their_source_roles() {
    let source = r#"
quote(context: Other, do: Quoted)
quote(do: Kernel.unquote(id(Elixir.String)))
quote(do: T.unquote(Names.pick())(Ignored, unquote(Argument)))
quote(unquote: false, do: T.unquote(Literal))
quote(do: quote(do: unquote(Inner)))
quote(bind_quoted: [x: Outer], unquote: true, do: unquote(Explicit))
"#;
    let found: Vec<_> = roles(source, false)
        .into_iter()
        .map(|(line, _, role, module)| (line, role, module))
        .collect();
    assert_eq!(
        found,
        vec![
            (2, Role::Value, "Elixir.Other".into()),
            (3, Role::Value, "Elixir.String".into()),
            (4, Role::Call, "Elixir.Names".into()),
            (4, Role::Value, "Elixir.Argument".into()),
            (7, Role::Value, "Elixir.Outer".into()),
            (7, Role::Value, "Elixir.Explicit".into()),
        ]
    );
}

#[test]
fn grouped_use_traces_the_expanded_base_and_leaves_suffixes_alone() {
    assert_eq!(
        traced("alias Used, as: U\nuse U.{Left, Right}, :option"),
        vec![(2, 5, "Elixir.Used".into())]
    );
}
