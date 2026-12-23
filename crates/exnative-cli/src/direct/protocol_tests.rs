//! Check the values retained by the evaluator across file boundaries.
use super::{lower, project};
use crate::test_support::sandbox;
use crate::wire::{Implementation, Node};
use exnative_expander::library::Library;
use std::fs;

const PROTOCOL: &str = "defprotocol Scale do\n  def value(x)\nend";
const INTEGER: &str = "defimpl Scale, for: Integer do\n  def value(x), do: x * 3\nend";
const CACHE: &str = r#"
defmodule Cached do
  @which Scale.impl_for(3)
  def which, do: @which
end
"#;
const CALLER: &str = r#"
defmodule Consumer do
  @which Cached.which()
  @amount Scale.value(3)
  def which, do: @which
  def amount, do: @amount
end
"#;

#[test]
fn protocol_attributes_see_the_same_implementation_in_every_file_order() {
    let together = [PROTOCOL, INTEGER, CACHE].join("\n");
    let nested = [INTEGER, CACHE].join("\n");
    for files in [
        vec![PROTOCOL, CACHE, INTEGER, CALLER],
        vec![CALLER, INTEGER, CACHE, PROTOCOL],
        vec![PROTOCOL, &nested, CALLER],
        vec![&together, CALLER],
    ] {
        let temp = sandbox();
        let root = temp.path();
        fs::write(
            root.join("mix.exs"),
            r#"
defmodule ScaleExample.MixProject do
  use Mix.Project
  def project, do: [app: :scale, version: "0.1.0"]
end
"#,
        )
        .unwrap();
        let dir = root.join("lib");
        fs::create_dir(&dir).unwrap();
        for (index, source) in files.iter().enumerate() {
            fs::write(dir.join(format!("{index}.ex")), source).unwrap();
        }
        let program =
            project::compile(root, &Library::default().without_vm(), Default::default()).unwrap();
        assert!(program.warnings.is_empty(), "{:?}", program.warnings);
        let read = |name: &str| {
            let f = program
                .functions
                .iter()
                .find(|f| f.module == "Consumer" && f.name == name)
                .unwrap();
            let Some(Implementation::Direct { body, .. }) = &f.implementation else {
                panic!("expected literal in {name}")
            };
            &body.node
        };
        assert!(matches!(read("amount"), Node::Integer { decimal } if decimal == "9"));
        assert!(
            matches!(read("which"), Node::Atom { value, .. } if value == "Elixir.Scale.Integer")
        );
    }
}

#[test]
fn missing_protocol_and_unhandled_declarations_fail_closed() {
    let documented = lower(
        "ok.ex",
        "defprotocol Scale do\n @moduledoc ~S\"docs\"\n @type t :: term()\n @spec value(t) :: term()\n def value(x)\nend",
        Some(Default::default()),
    );
    if let Err(failure) = documented {
        panic!("{}", failure.0.message);
    }
    for (source, reason) in [
        (
            format!("{INTEGER}\n{PROTOCOL}"),
            "unavailable protocol Elixir.Scale",
        ),
        (
            "defprotocol Scale do\n @before_compile Hook\n def value(x)\nend".into(),
            "protocol head",
        ),
        (
            "defprotocol Scale do\n def value()\nend".into(),
            "plain argument variables",
        ),
    ] {
        let Err(failure) = lower("bad.ex", &source, Some(Default::default())) else {
            panic!("accepted {source}");
        };
        assert!(failure.0.message.contains(reason), "{}", failure.0.message);
    }
}

#[test]
fn builtin_lookup_preserves_the_declared_target_atom() {
    let source = format!(
        "{PROTOCOL}\n{}\n{}",
        INTEGER.replace("for: Integer", "for: :Integer"),
        r#"
defmodule Reader do
  @which Scale.impl_for(2)
  @target Scale.Integer.__impl__(:for)
  def which, do: @which
  def target, do: @target
end
"#
    );
    let program = lower("tag.ex", &source, Some(Default::default())).unwrap();
    for (name, expected) in [("which", "Elixir.Scale.Integer"), ("target", "Integer")] {
        let function = program
            .functions
            .iter()
            .find(|f| f.module == "Reader" && f.name == name)
            .unwrap();
        let Some(Implementation::Direct { body, .. }) = &function.implementation else {
            panic!("expected literal in {name}")
        };
        assert!(matches!(&body.node, Node::Atom { value, .. } if value == expected));
    }
}
