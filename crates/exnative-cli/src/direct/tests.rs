use super::lower;
use crate::analysis::{FunctionId, Target, analyze};

#[test]
fn recursive_state_can_forward_to_a_literal_base_state() {
    use crate::analysis::Type;
    crate::compiler_stack::with_compiler_stack(|| {
        let text = r#"
defmodule States do
  defp finish(n), do: n
  defp walk(0, nil), do: finish(42)
  defp walk(n, nil), do: walk(n - 1, 1)
  defp walk(n, q) when n > 0, do: walk(n - 1, q)
  defp walk(0, _q), do: walk(0, nil)
  def main, do: IO.inspect(walk(5, nil))
end
"#;
        for (base, next) in [
            ("nil", "1"),
            ("0", ":quoted"),
            (r#""""#, ":quoted"),
            ("{:state, 0}", ":quoted"),
        ] {
            let body = text
                .replace("nil", base)
                .replace("n - 1, 1)", &format!("n - 1, {next})"));
            let source = lower("states.ex", &body, Some(Default::default())).unwrap();
            for target in [Target::Native, Target::Actor] {
                let program = analyze(
                    &source.functions,
                    &source.project,
                    FunctionId::new("States", "main", 0),
                    target,
                )
                .unwrap();
                let mut checked = 0;
                for f in program
                    .functions
                    .values()
                    .filter(|f| f.origin.name == "walk")
                {
                    assert!(matches!(f.body.ty, Type::Integer));
                    checked += 1;
                }
                assert!(checked >= 2);
            }
        }
    });
}

#[test]
fn recursive_batch_preserves_the_accumulator_in_tuple_patterns() {
    use crate::analysis::Type;
    use crate::shapes::Shape;
    crate::compiler_stack::with_compiler_stack(|| {
        let text = r#"
defmodule Batch do
  defp reduce(0, acc), do: {:halt, {:early, [0 | acc]}}
  defp reduce(item, acc), do: {:cont, [item | acc]}

  defp consume(state, [item | rest], {:cont, acc}) do
    command = reduce(item, acc)
    consume(state, rest, command)
  end

  defp consume(state, [], {:cont, acc} = command) do
    case next(state) do
      {:halt, _} -> {:halted, acc}
      {items, successor} -> consume(successor, items, command)
      _ -> raise("bad batch")
    end
  end

  defp consume(_state, _pending, {:halt, {:early, acc}}), do: {:halted, acc}

  defp next([]), do: {:halt, []}
  defp next([item | rest]), do: {[item], rest}
  def main, do: IO.inspect(consume([1, 2], [], {:cont, []}))
end
"#;
        let single = text.replace(
            "command = reduce(item, acc)",
            "command = {:cont, [item | acc]}",
        );
        for body in [single.as_str(), text] {
            let source = lower("batch.ex", body, Some(Default::default())).unwrap();
            for target in [Target::Native, Target::Actor] {
                let program = analyze(
                    &source.functions,
                    &source.project,
                    FunctionId::new("Batch", "main", 0),
                    target,
                )
                .unwrap();
                let shapes = &program.shapes;
                let integers = |ty| matches!(shapes.list_element(ty), Some(Some(Type::Integer)));
                let mut checked = 0;
                for f in program
                    .functions
                    .values()
                    .filter(|f| f.origin.name == "consume")
                {
                    let commands = shapes.alternatives(&f.params[2].1);
                    if !commands.iter().any(|&ty| matches!(shapes.get(ty), Some(Shape::Tuple(fields)) if integers(fields[1]))) {
                        continue;
                    }
                    for &result in shapes.alternatives(&f.body.ty) {
                        let Some(Shape::Tuple(fields)) = shapes.get(result) else {
                            panic!("expected a halted tuple");
                        };
                        assert_eq!(fields.len(), 2);
                        assert!(integers(fields[1]), "lost the accumulator in {result:?}");
                        checked += 1;
                    }
                }
                assert!(checked > 0, "missing nonempty accumulator");
            }
        }
    });
}

#[test]
fn callback_reentry_uses_the_outer_folds_integer_result() {
    use crate::analysis::Type;
    crate::compiler_stack::with_compiler_stack(|| {
        let text = r#"
defmodule T do
  defp cycle(n), do: fold(n, 0, &outer/1)
  defp fold(0, acc, _next), do: acc
  defp fold(n, _acc, next), do: next.(n - 1)
  defp outer(n), do: byte_size(fold(n, "x", &inner/1))
  defp inner(n), do: <<cycle(n)::16>>
  def main, do: IO.inspect(cycle(5))
end
"#;
        let source = lower("fold.ex", text, Some(Default::default())).unwrap();
        let cycle = FunctionId::new("T", "cycle", 1);
        for target in [Target::Native, Target::Actor] {
            let program = analyze(
                &source.functions,
                &source.project,
                FunctionId::new("T", "main", 0),
                target,
            )
            .unwrap();
            assert!(matches!(program.functions[&cycle].body.ty, Type::Integer));
        }
    });
}

#[test]
fn recursive_list_result_is_independent_of_clause_and_function_order() {
    use crate::analysis::Type;
    crate::compiler_stack::with_compiler_stack(|| {
        let base = "def walk(0, acc), do: Enum.reverse(acc)";
        let step = "def walk(n, acc) when n > 0, do: walk(n - 1, [n | acc])";
        let main = "def main, do: IO.inspect(walk(5, []))";
        for (a, b) in [(base, step), (step, base)] {
            for lines in [[a, b, main], [main, a, b]] {
                let text = format!("defmodule T do\n{}\nend\n", lines.join("\n"));
                let source = lower("order.ex", &text, Some(Default::default())).unwrap();
                for (target, name) in [(Target::Native, "native"), (Target::Actor, "actor")] {
                    let program = analyze(
                        &source.functions,
                        &source.project,
                        FunctionId::new("T", "main", 0),
                        target,
                    )
                    .unwrap();
                    let integers =
                        |ty| matches!(program.shapes.list_element(ty), Some(Some(Type::Integer)));
                    let mut walks = program
                        .functions
                        .values()
                        .filter(|f| f.origin.name == "walk" && integers(f.params[1].1));
                    let walk = walks.next().expect("missing nonempty accumulator");
                    assert!(integers(walk.body.ty), "{name}: {text}");
                    assert!(walks.next().is_none(), "{name}: {text}");
                }
            }
        }
    });
}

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
