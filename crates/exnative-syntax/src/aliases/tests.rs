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
