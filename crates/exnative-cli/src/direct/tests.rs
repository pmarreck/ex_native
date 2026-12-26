use super::lower;
use crate::analysis::{FunctionId, Target, analyze};

#[test]
fn mix_helpers_read_build_configuration_without_becoming_runtime_functions() {
    use crate::wire::{Implementation, Node};
    use exnative_expander::library::Library;
    use std::fs;

    crate::compiler_stack::with_compiler_stack(|| {
        let temp = crate::test_support::sandbox();
        let root = temp.path();
        let write = |path: &str, text: &str| {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write(
            "mix.exs",
            r#"
defmodule Site.MixProject do
  use Mix.Project
  def project, do: [app: :site, version: "0.1.0", deps: [{:demo, path: "deps/demo"}]]
end
"#,
        );
        write(
            "lib/site.ex",
            "defmodule Site do\n  @layout Demo.MixProject.setting()\n  def main, do: @layout\nend",
        );
        write(
            "deps/demo/mix.exs",
            r#"
defmodule Demo.MixProject do
  use Mix.Project
  @default :old
  def project, do: [app: :demo, version: "0.1.0"]
  def setting, do: lookup()
  defp lookup, do: Application.get_env(:demo, :layout, @default)
end
"#,
        );
        write(
            "deps/demo/lib/demo.ex",
            r#"
defmodule Demo do
  @layout Demo.MixProject.setting()
  def value, do: @layout
end
"#,
        );
        let compile =
            || super::project::compile(root, &Library::default().without_vm(), Default::default());
        for expected in ["old", "new"] {
            if expected == "new" {
                write(
                    "config/config.exs",
                    "import Config\nconfig :demo, layout: :new\n",
                );
            }
            let program = compile().unwrap();
            assert!(
                !program
                    .functions
                    .iter()
                    .any(|f| f.module.ends_with(".MixProject"))
            );
            for (module, name) in [("Demo", "value"), ("Site", "main")] {
                let f = program
                    .functions
                    .iter()
                    .find(|f| f.module == module && f.name == name)
                    .unwrap();
                let Some(Implementation::Direct { body, .. }) = &f.implementation else {
                    panic!("expected a constant application setting")
                };
                assert!(matches!(&body.node, Node::Atom { value, .. } if value == expected));
            }
        }
    });
}

#[test]
fn nested_case_subjects_are_lowered_once_per_pass() {
    use crate::analysis::CASE_VISITS;
    crate::compiler_stack::with_compiler_stack(|| {
        let visits = |depth| {
            let mut subject = "0".to_owned();
            for _ in 0..depth {
                subject = format!("(case {subject} do _ -> 1 end)");
            }
            let text = format!("defmodule Nest do\n  def main, do: {subject}\nend");
            let source = lower("nest.ex", &text, Some(Default::default())).unwrap();
            CASE_VISITS.set(0);
            analyze(
                &source.functions,
                &source.project,
                FunctionId::new("Nest", "main", 0),
                Target::Native,
            )
            .unwrap();
            CASE_VISITS.get()
        };
        let passes = visits(1);
        assert!(passes > 0);
        assert_eq!(visits(6), 6 * passes);
    });
}

#[test]
fn actor_contracts_distinguish_pids_from_references() {
    crate::compiler_stack::with_compiler_stack(|| {
        let text = r#"
defmodule Identities do
  @spec check(pid(), reference()) :: {pid(), reference()}
  def check(p, r), do: {p, r}
  def valid, do: check(self(), make_ref())
  def swapped, do: check(make_ref(), self())
  @spec wrong() :: {pid(), reference()}
  def wrong, do: {self(), self()}
end
"#;
        let source = lower("identities.ex", text, Some(Default::default())).unwrap();
        let entry = |name| {
            analyze(
                &source.functions,
                &source.project,
                FunctionId::new("Identities", name, 0),
                Target::Actor,
            )
        };
        entry("valid").unwrap();
        for name in ["swapped", "wrong"] {
            let error = entry(name).err().expect("wrong process identity type");
            assert_eq!(error.code, "EXN-TYPE-CONTRACT", "{error:?}");
        }
    });
}

#[test]
fn deprecated_char_list_warns_once_per_old_call() {
    crate::compiler_stack::with_compiler_stack(|| {
        let text = "defmodule Legacy do
  def a(x), do: to_char_list(x)
  def b(x), do: Kernel.to_char_list(x)
  def c(x), do: to_charlist(x)
end";
        let source = lower("legacy.ex", text, Some(Default::default())).unwrap();
        let sites: Vec<_> = source
            .warnings
            .iter()
            .map(|warning| {
                assert_eq!(warning.severity, "warning");
                assert_eq!(
                    warning.message,
                    "Kernel.to_char_list/1 is deprecated, use Kernel.to_charlist/1 instead"
                );
                let span = warning.span.as_ref().unwrap();
                (span.file.as_str(), span.line, span.column)
            })
            .collect();
        assert_eq!(sites, [("legacy.ex", 2, 17), ("legacy.ex", 3, 24)]);
    });
}

#[test]
fn map_operations_preserve_only_proven_non_struct_values() {
    crate::compiler_stack::with_compiler_stack(|| {
        let text = r#"
defmodule KeyTest do
  defp key(true), do: :__struct__
  defp key(false), do: :ordinary
  defp base(k), do: :maps.put(:seen, true, :maps.put(k, 1, %{}))
  defp branch(true, k), do: base(k)
  defp branch(false, k), do: :maps.put(k, KeyTest, %{})
  def safe, do: inspect(base(key(true)))
  def explicit, do: inspect(%{__struct__: 1, name: KeyTest})
  def dynamic, do: inspect(:maps.put(key(true), KeyTest, base(:a)))
  def merged, do: inspect(:maps.merge(base(:a), :maps.put(key(true), KeyTest, %{})))
  def joined, do: inspect(branch(false, key(true)))
  def pair, do: inspect(:proplists.to_map([{:__struct__, KeyTest}]))
  def flag, do: inspect(:proplists.to_map([:__struct__]))
  def normal, do: inspect(:proplists.to_map([:fast, {:name, :first}, {:name, :last}]))
end
"#;
        let work = crate::test_support::sandbox();
        let file = work.path().join("map_keys.ex");
        std::fs::write(&file, text).unwrap();
        let source = super::compile(&file, false).unwrap();
        let entry = |name| {
            analyze(
                &source.functions,
                &source.project,
                FunctionId::new("KeyTest", name, 0),
                Target::Native,
            )
        };
        for name in ["safe", "explicit", "normal"] {
            entry(name).unwrap();
        }
        for name in ["dynamic", "merged", "joined", "pair", "flag"] {
            let error = entry(name).err().expect("possible struct tag");
            assert_eq!(error.code, "EXN-TYPE", "{name}: {error:?}");
            assert!(
                error.message.contains("Kernel.inspect/1"),
                "{name}: {error:?}"
            );
        }
    });
}

#[test]
fn macro_definition_files_do_not_leak_into_local_functions() {
    crate::compiler_stack::with_compiler_stack(|| {
        let text = r#"
defmodule Provider do
  defmacro install do
    quote file: "provider.ex", line: 42 do
      def installed(), do: :installed
    end
  end
end
defmodule Consumer do
  require Provider
  Provider.install()
  def local(), do: :local
end
"#;
        let source = lower("consumer.ex", text, Some(Default::default())).unwrap();
        let file = |name: &str| {
            let def = source
                .functions
                .iter()
                .find(|f| f.module == "Consumer" && f.name == name)
                .unwrap();
            def.span.file.as_str()
        };
        assert_eq!(file("installed"), "provider.ex");
        assert_eq!(file("local"), "consumer.ex");
    });
}

#[test]
fn assertion_error_carries_the_mailbox_context_into_rescue() {
    crate::compiler_stack::with_compiler_stack(|| {
        let text = r#"
defmodule Missing do
  def run do
    {:messages, waiting} = Process.info(self(), :messages)
    raise ExUnit.AssertionError, message: "missing", context: {:mailbox, [], waiting}
  rescue
    e in ExUnit.AssertionError -> {e.message, e.context, e.args}
  end
end
"#;
        let source = lower("missing.ex", text, Some(Default::default())).unwrap();
        analyze(
            &source.functions,
            &source.project,
            FunctionId::new("Missing", "run", 0),
            Target::Actor,
        )
        .unwrap();
    });
}

#[test]
fn received_patterns_bind_values_but_not_attributes_or_segment_types() {
    crate::compiler_stack::with_compiler_stack(|| {
        let text = r#"
defmodule PatternProbe do
  import ExUnit.Assertions
  @tag :tag
  def run(n) do
    assert_received {:m, <<"a", rest::binary>>}
    assert_received <<x::binary-size(n), _::binary>>
    assert_received <<y::binary-size(^n), _::binary>>
    assert_received {@tag, value}
    {rest, x, y, value}
  end
end
"#;
        lower("patterns.ex", text, Some(Default::default())).unwrap();
    });
}

#[test]
fn received_assertions_bind_the_message_and_preserve_pins() {
    crate::compiler_stack::with_compiler_stack(|| {
        let text = r#"
defmodule Inbox do
  import ExUnit.Assertions
  def run do
    key = :wanted
    send(self(), {:item, :other, 1})
    send(self(), {:item, key, 2})
    got = assert_received {:item, ^key, value} when value > 1
    refute_received {:ignored, _}
    {got, value, Process.info(self(), :messages)}
  end
end
"#;
        let source = lower("inbox.ex", text, Some(Default::default())).unwrap();
        analyze(
            &source.functions,
            &source.project,
            FunctionId::new("Inbox", "run", 0),
            Target::Actor,
        )
        .unwrap();
    });
}
