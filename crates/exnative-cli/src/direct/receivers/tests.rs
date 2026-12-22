mod forwarded_apply;
use super::super::{helpers, lower};
use std::collections::BTreeSet;

#[test]
fn constant_map_keys_do_not_create_receiver_roles() {
    let compiled = lower(
        "roles.ex",
        r#"defmodule Roles do
          def main, do: pass(Example, Example, Example)
          def pass(key, target, data), do: forward(target, key, data)
          defp forward(target, key, data) do
            {Kernel.struct!(target, []), :maps.remove(key, %{}), data}
          end
        end"#,
        Some(Default::default()),
    )
    .unwrap();
    let pass = compiled
        .functions
        .iter()
        .find(|f| f.name == "pass")
        .unwrap();
    assert_eq!(pass.module_params, [1]);
    assert_eq!(pass.literal_params, [0]);
    assert_eq!(
        compiled.references[0].receivers,
        BTreeSet::from([(2, 39, "Elixir.Example".into())])
    );
}

#[test]
fn spawn_specializes_the_function_but_only_the_receiver_is_a_module() {
    let text = r#"defmodule Roles do
          def main, do: pass(Example, Example, Example)
          def pass(owner, operation, data), do: spawn_monitor(owner, operation, [data])
        end"#;
    let compiled = lower("roles.ex", text, Some(Default::default())).unwrap();
    let pass = compiled
        .functions
        .iter()
        .find(|f| f.name == "pass")
        .unwrap();
    assert_eq!(pass.module_params, [0]);
    assert_eq!(pass.literal_params, [1]);
    assert_eq!(
        compiled.references[0].receivers,
        BTreeSet::from([(2, 30, "Elixir.Example".into())])
    );
}

#[test]
fn timer_module_roles_survive_forwarding_without_changing_atoms() {
    for api in ["apply_after", "apply_interval", "apply_repeatedly"] {
        let text = format!(
            r#"defmodule Roles do
          def main, do: pass(Example, Example, Example)
          def pass(owner, operation, data), do: :timer.{api}(1, owner, operation, [data])
        end"#
        );
        let compiled = lower("roles.ex", &text, Some(Default::default())).unwrap();
        let pass = compiled
            .functions
            .iter()
            .find(|f| f.name == "pass")
            .unwrap();
        assert_eq!(pass.module_params, [0], "{api}");
        assert_eq!(pass.literal_params, [1], "{api}");
        assert_eq!(
            compiled.references[0].receivers,
            BTreeSet::from([(2, 30, "Elixir.Example".into())]),
            "{api}"
        );
    }
}

#[test]
fn map_patterns_follow_keys_instead_of_matching_aliases_by_order() {
    let source = r#"defmodule Roles do
  def resolve do
    %{key: key, providers: [provider]} = %{providers: [Index], key: Index}
    GenServer.whereis({:via, provider, key})
  end
end"#;
    let compiled = lower("roles.ex", source, Some(Default::default())).unwrap();
    let column = source.lines().nth(2).unwrap().find("Index").unwrap() + 1;
    assert_eq!(
        compiled.references[0].receivers,
        BTreeSet::from([(3, column, "Elixir.Index".into())])
    );
}

#[test]
fn with_results_exclude_generator_patterns_effects_and_keys() {
    let source = r#"defmodule Roles do
  def resolve(input) do
    provider =
      with Example <- input do
        IO.inspect(Example)
        Example
      else
        Other -> Example
        _ -> Other
      end
    GenServer.whereis({:via, provider, Example})
  end
end"#;
    let compiled = lower("roles.ex", source, Some(Default::default())).unwrap();
    assert_eq!(
        compiled.references[0].receivers,
        BTreeSet::from([
            (6, 9, "Elixir.Example".into()),
            (8, 18, "Elixir.Example".into()),
            (9, 14, "Elixir.Other".into()),
        ])
    );
}

#[test]
fn export_query_separates_module_function_and_data() {
    for api in ["function_exported?", ":erlang.function_exported"] {
        let text = format!(
            r#"defmodule Roles do
          def main, do: pass(Example, Example, Example)
          def pass(owner, operation, data), do: {{query(operation, owner), data}}
          defp query(operation, owner), do: {api}(owner, operation, 0)
        end"#
        );
        let compiled = lower("roles.ex", &text, Some(Default::default())).unwrap();
        for name in ["pass", "query"] {
            let f = compiled.functions.iter().find(|f| f.name == name).unwrap();
            let receiver = usize::from(name == "query");
            assert_eq!(f.module_params, [receiver], "{api} via {name}");
            assert_eq!(f.literal_params, [1 - receiver], "{api} via {name}");
        }
        assert_eq!(
            compiled.references[0].receivers,
            BTreeSet::from([(2, 30, "Elixir.Example".into())]),
            "{api}"
        );
    }
}

#[test]
fn logger_handler_module_is_independent_of_id_and_options() {
    for (args, linked) in [
        ("Example, Example, Example", false),
        (":logger_std_h, Example, :logger_std_h", false),
        ("Example, :logger_std_h, Example", true),
    ] {
        let text = format!(
            r#"defmodule Roles do
          def main, do: pass({args})
          def pass(id, owner, data), do: forward(owner, id, data)
          defp forward(owner, id, data), do: :logger.add_handler(id, owner, data)
        end"#
        );
        let compiled = lower("roles.ex", &text, Some(Default::default())).unwrap();
        for (name, index) in [("pass", 1), ("forward", 0)] {
            let f = compiled.functions.iter().find(|f| f.name == name).unwrap();
            assert_eq!(f.module_params, [index], "{args}");
        }
        let refs = &compiled.references[0];
        assert_eq!(
            refs.helpers.contains(&helpers::Helper::LoggerStandard),
            linked,
            "{args}"
        );
        let aliases = match args {
            "Example, Example, Example" => BTreeSet::from([(2, 39, "Elixir.Example".into())]),
            ":logger_std_h, Example, :logger_std_h" => {
                BTreeSet::from([(2, 45, "Elixir.Example".into())])
            }
            _ => BTreeSet::new(),
        };
        assert_eq!(refs.receivers, aliases, "{args}");
    }
}

#[test]
fn scanner_specialization_keeps_only_the_module_role() {
    for encoding in ["", ":unicode, "] {
        let text = format!(
            r#"defmodule Roles do
          def main, do: pass(Example, Example, Example)
          def pass(name, owner, data), do: forward(owner, name, data)
          def forward(m, f, arg), do: :io.request(self(), {{:get_until, {encoding}"", m, f, [arg]}})
          def chunk(state, :eof), do: state
          def chunk(state, data), do: [data | state]
          def done(state, input), do: chunk(state, input)
        end"#
        );
        let compiled = lower("roles.ex", &text, Some(Default::default())).unwrap();
        for (name, modules, literals) in [
            ("pass", &[1][..], &[0][..]),
            ("forward", &[0], &[1]),
            ("chunk", &[], &[1]),
            ("done", &[], &[1]),
        ] {
            let f = compiled.functions.iter().find(|f| f.name == name).unwrap();
            assert_eq!(f.module_params, modules, "{name}");
            assert_eq!(f.literal_params, literals, "{name}");
        }
        assert_eq!(
            compiled.references[0].receivers,
            BTreeSet::from([(2, 39, "Elixir.Example".into())])
        );
    }
}

#[test]
fn scanner_tuple_is_a_callback_only_in_a_request() {
    for (call, has_receiver) in [
        (
            ":io.request(self(), {:get_until, :unicode, :prompt, Example, Example, [Example]})",
            true,
        ),
        (
            ":io.request({:get_until, :prompt, Example, Example, [Example]})",
            true,
        ),
        (
            ":io.request(self(), {:other, :prompt, Example, Example, [Example]})",
            false,
        ),
        ("{:get_until, :prompt, Example, Example, [Example]}", false),
    ] {
        let text = format!("defmodule Roles do\n  def main, do: {call}\nend");
        let compiled = lower("roles.ex", &text, Some(Default::default())).unwrap();
        let expected = if has_receiver {
            let column = text.lines().nth(1).unwrap().find("Example").unwrap() + 1;
            BTreeSet::from([(2, column, "Elixir.Example".into())])
        } else {
            BTreeSet::new()
        };
        assert_eq!(compiled.references[0].receivers, expected, "{call}");
    }
}

#[test]
fn forwarded_erlang_receivers_link_their_provider_without_aliases() {
    for operation in [
        ":erlang.function_exported(owner, name, 0)",
        "function_exported?(owner, name, 0)",
        ":erlang.apply(owner, name, [])",
        "owner.get_primary_config()",
    ] {
        for (args, linked) in [
            (":get_primary_config, :logger, :other", true),
            (":logger, :other, :logger", false),
        ] {
            let text = format!(
                r#"defmodule Roles do
              def main, do: pass({args})
              defp pass(name, owner, data), do: forward(owner, data, name)
              defp forward(owner, data, name), do: {{{operation}, data}}
            end"#
            );
            let compiled = lower("roles.ex", &text, Some(Default::default())).unwrap();
            let refs = &compiled.references[0];
            assert_eq!(
                refs.helpers.contains(&helpers::Helper::Logger),
                linked,
                "{operation} {args}"
            );
            assert!(refs.receivers.is_empty(), "{operation} {args}");
        }
    }
}

#[test]
fn gen_server_start_specializes_only_the_callback_across_forwarders() {
    for call in [
        "GenServer.start(callback, data)",
        "GenServer.start_link(callback, data, name: name)",
        ":gen_server.start(callback, data, [])",
        ":gen_server.start_link({:local, name}, callback, data, [])",
    ] {
        let source = format!(
            r#"defmodule Roles do
          def main, do: pass(Example, Example, Example)
          defp pass(data, owner, name), do: launch(owner, name, data)
          defp launch(callback, name, data), do: {call}
        end"#
        );
        let compiled = lower("roles.ex", &source, Some(Default::default())).unwrap();
        for (name, index) in [("pass", 1), ("launch", 0)] {
            let function = compiled.functions.iter().find(|f| f.name == name).unwrap();
            assert_eq!(function.module_params, [index], "{call}");
        }
        assert_eq!(
            compiled.references[0].receivers,
            BTreeSet::from([(2, 39, "Elixir.Example".into())]),
            "{call}"
        );
    }
}

#[test]
fn server_names_and_messages_are_not_callback_modules() {
    for call in [
        "GenServer.call(Example, Example)",
        ":gen_server.cast(Example, Example)",
        "GenServer.stop(Example)",
        ":gen_server.reply(Example, Example)",
    ] {
        let source = format!("defmodule Roles do\n  def main, do: {call}\nend");
        let compiled = lower("roles.ex", &source, Some(Default::default())).unwrap();
        assert!(compiled.references[0].receivers.is_empty(), "{call}");
    }
}

#[test]
fn supervisor_child_modules_exclude_inputs_and_names() {
    for (api, recognized) in [("Supervisor", true), ("Other", false)] {
        let text = format!(
            r#"defmodule Roles do
          def main, do: {api}.start_link([Example, {{Example, Example}}, %{{id: Example}}], name: Example)
          def forward(a,b,c), do: {api}.start_link([{{b,a}}, c], name: a)
        end"#
        );
        let compiled = lower("roles.ex", &text, Some(Default::default())).unwrap();
        let forward = compiled
            .functions
            .iter()
            .find(|f| f.name == "forward")
            .unwrap();
        let mut aliases = BTreeSet::new();
        if recognized {
            for (column, _) in text
                .lines()
                .nth(1)
                .unwrap()
                .match_indices("Example")
                .take(2)
            {
                aliases.insert((2, column + 1, "Elixir.Example".into()));
            }
        }
        assert_eq!(compiled.references[0].receivers, aliases, "{api}");
        assert_eq!(
            forward.module_params,
            if recognized { vec![1, 2] } else { vec![] },
            "{api}"
        );
    }
}

#[test]
fn child_spec_roles_follow_only_the_callback_module() {
    let text = r#"defmodule Roles do
  def main do
    pair = {Worker, Worker}
    Supervisor.child_spec(pair, id: Worker)
    Supervisor.child_spec(Worker, id: Worker)
    Supervisor.child_spec({Worker, Worker}, id: Worker)
    Other.child_spec({Worker, Worker}, id: Worker)
  end
  def forward(a,b), do: Supervisor.child_spec({b,a}, id: a)
end"#;
    let compiled = lower("roles.ex", text, Some(Default::default())).unwrap();
    let aliases = [3, 5, 6]
        .into_iter()
        .map(|line| {
            let column = text.lines().nth(line - 1).unwrap().find("Worker").unwrap() + 1;
            (line, column, "Elixir.Worker".into())
        })
        .collect();
    assert_eq!(compiled.references[0].receivers, aliases);
    let forward = compiled
        .functions
        .iter()
        .find(|f| f.name == "forward")
        .unwrap();
    assert_eq!(forward.module_params, vec![1]);
}

#[test]
fn copied_registrations_keep_directory_roles_separate_from_data() {
    let source = r#"defmodule Roles do
  def main do
    data({:via, Example, :key})
    forward({:via, Example, Example})
  end
  defp data(value), do: value
  defp forward(address) do
    saved = address
    open(saved)
  end
  defp open(address) do
    copy = address
    GenServer.start(__MODULE__, 1, name: copy)
  end
end"#;
    let compiled = lower("roles.ex", source, Some(Default::default())).unwrap();
    let column = source.lines().nth(3).unwrap().find("Example").unwrap() + 1;
    assert_eq!(
        compiled.references[0].receivers,
        BTreeSet::from([(4, column, "Elixir.Example".into())])
    );
    for function in &compiled.functions {
        let expected: &[usize] = match function.name.as_str() {
            "open" | "forward" => &[0],
            _ => &[],
        };
        assert_eq!(function.registration_params, expected, "{}", function.name);
        assert!(function.module_params.is_empty());
    }
}

#[test]
fn client_forwarding_respects_module_shadowing_and_key_data() {
    let source = r#"defmodule Sender do
  def main, do: request({:via, Example, Example})
  defp request(address), do: GenServer.call(address, :read)
end"#;
    let column = source.lines().nth(1).unwrap().find("Example").unwrap() + 1;
    // Load a separate project file first. The standalone expander
    // also reports a redefinition warning for a built-in module.
    let file = "provider.ex";
    let (forms, _) =
        super::super::parse(file, "defmodule GenServer do\n  def other(), do: nil\nend").unwrap();
    let exnative_expander::Expansion::Modules { modules, .. } =
        super::super::expand_file_from(&forms, file, std::path::Path::new("."), Default::default())
            .unwrap()
    else {
        panic!("missing shadowing module")
    };
    let mut shadow = super::super::exports::Exports::default();
    for module in &modules {
        shadow.record(module);
    }
    assert!(shadow.defines_module("Elixir.GenServer"));
    for (exports, expected, indices) in [
        (
            Default::default(),
            BTreeSet::from([(2, column, "Elixir.Example".to_string())]),
            vec![0],
        ),
        (shadow, BTreeSet::new(), vec![]),
    ] {
        let compiled = lower("sender.ex", source, Some((Default::default(), exports))).unwrap();
        assert_eq!(compiled.references[0].receivers, expected);
        let request = compiled
            .functions
            .iter()
            .find(|f| f.name == "request")
            .unwrap();
        assert_eq!(request.registration_params, indices);
    }
}

#[test]
fn matching_eof_and_looking_up_a_key_are_data_operations() {
    let text = r#"defmodule Roles do
      def parse(:eof), do: :done
      def parse(value), do: value
      def remove(key), do: :maps.remove(key, %{})
      def route(module, method), do: function_exported?(module, method, 0)
    end"#;
    let compiled = lower("roles.ex", text, Some(Default::default())).unwrap();
    for (name, modules) in [("parse", &[][..]), ("remove", &[]), ("route", &[0])] {
        let f = compiled.functions.iter().find(|f| f.name == name).unwrap();
        assert_eq!(f.module_params, modules, "{name}");
    }
}

#[test]
fn captures_specialize_only_the_version_used_as_owner() {
    let compiled = lower(
        "roles.ex",
        r#"defmodule Roles do
          def main, do: pass(Example, Example, Example)
          def pass(data, owner, next) do
            copy = owner
            f = &copy.run/1
            copy = next
            {f, data, copy}
          end
        end"#,
        Some(Default::default()),
    )
    .unwrap();
    let pass = compiled
        .functions
        .iter()
        .find(|f| f.name == "pass")
        .unwrap();
    assert_eq!(pass.module_params, [1]);
    assert!(pass.literal_params.is_empty());
    assert_eq!(
        compiled.references[0].receivers,
        BTreeSet::from([(2, 39, "Elixir.Example".into())])
    );
}

#[test]
fn an_ordinary_keyword_key_does_not_select_an_environment_cell() {
    let compiled = lower(
        "keywords.ex",
        r#"defmodule Roles do
          def main, do: lookup([{Example, 5}], Example)
          def lookup(options, key), do: Keyword.get(options, key, nil)
        end"#,
        Some(Default::default()),
    )
    .unwrap();
    let lookup = compiled
        .functions
        .iter()
        .find(|f| f.name == "lookup")
        .unwrap();
    assert!(lookup.read_params.is_empty());
    assert!(lookup.module_params.is_empty());
    assert!(compiled.references[0].receivers.is_empty());
}
