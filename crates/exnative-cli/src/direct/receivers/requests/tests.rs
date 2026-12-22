use super::super::super::lower;
use std::collections::BTreeSet;

#[test]
fn saved_callback_tuples_keep_only_the_receiver() {
    for (request, call) in [
        (
            "{:get_until, Example, Example, Example, [Example]}",
            ":io.request(copy)",
        ),
        (
            "{:get_until, :unicode, Example, Example, Example, [Example]}",
            ":io.request(self(), copy)",
        ),
        (
            "{Example, Example, [Example]}",
            "Registry.dispatch(Example, Example, copy)",
        ),
        (
            "{Example, Example, [Example]}",
            "Registry.dispatch(Example, Example, copy, [])",
        ),
    ] {
        let text = format!(
            "defmodule Roles do\n  def main do\n    saved = {request}\n    copy = saved\n    saved = {request}\n    {{{call}, saved}}\n  end\nend"
        );
        let compiled = lower("roles.ex", &text, Some(Default::default())).unwrap();
        let site = text
            .lines()
            .nth(2)
            .unwrap()
            .find("Example, Example, [")
            .unwrap()
            + 1;
        assert_eq!(
            compiled.references[0].receivers,
            BTreeSet::from([(3, site, "Elixir.Example".into())]),
            "{call}"
        );
    }
}

#[test]
fn saved_scanner_parameters_specialize_the_selector_without_marking_data() {
    let text = r#"defmodule Roles do
          def main, do: pass(Example, Example, Example)
          def pass(name, owner, data) do
            request = {:get_until, :unicode, data, owner, name, [data]}
            :io.request(self(), request)
          end
        end"#;
    let compiled = lower("roles.ex", text, Some(Default::default())).unwrap();
    let f = compiled
        .functions
        .iter()
        .find(|f| f.name == "pass")
        .unwrap();
    assert_eq!(f.module_params, [1]);
    assert_eq!(f.literal_params, [0]);
    assert_eq!(
        compiled.references[0].receivers,
        BTreeSet::from([(2, 39, "Elixir.Example".into())])
    );
}

#[test]
fn callback_results_exclude_effects_and_later_assignments() {
    let text = r#"defmodule Roles do
  def run(flag) do
    owner = Example
    saved = {:get_until, "", owner, :scan, []}
    owner = Example
    selected = if flag do
      {:get_until, "", Example, :scan, []}
      saved
    else
      {:get_until, "", Example, :scan, []}
    end
    {:io.request(selected), owner}
  end
end"#;
    let compiled = lower("roles.ex", text, Some(Default::default())).unwrap();
    assert_eq!(
        compiled.references[0].receivers,
        BTreeSet::from([
            (3, 13, "Elixir.Example".into()),
            (10, 24, "Elixir.Example".into())
        ])
    );
}

#[test]
fn forwarding_matches_the_protocol_and_argument_position() {
    for (tuple, send, receiver) in [
        (
            "{:get_until, Example, Example, Example, [Example]}",
            ":io.request(q)",
            true,
        ),
        (
            "{Example, Example, [Example]}",
            "Registry.dispatch(:name, :key, q)",
            true,
        ),
        (
            "{:get_until, Example, Example, Example, [Example]}",
            "Registry.dispatch(:name, :key, q)",
            false,
        ),
        ("{Example, Example, [Example]}", ":io.request(q)", false),
        ("{Example, Example, [Example]}", "q", false),
    ] {
        let text = format!(
            "defmodule Roles do\n  def main, do: relay({tuple}, {tuple})\n  def relay(p, q), do: route(q, p)\n  def route(q, data), do: {{{send}, data}}\nend"
        );
        let compiled = lower("roles.ex", &text, Some(Default::default())).unwrap();
        let site = text
            .lines()
            .nth(1)
            .unwrap()
            .rfind("Example, Example, [")
            .unwrap()
            + 1;
        let expected = if receiver {
            BTreeSet::from([(2, site, "Elixir.Example".into())])
        } else {
            BTreeSet::new()
        };
        assert_eq!(compiled.references[0].receivers, expected, "{text}");
    }
}

#[test]
fn source_module_named_registry_does_not_claim_callback_tuples() {
    use super::super::super::{expand_file_from, exports::Exports, parse};

    // Supply the project's own exports just as a separately compiled
    // module would. A standalone file would warn about redefinition.
    let file = "registry.ex";
    let (forms, _) = parse(
        file,
        "defmodule Registry do\n  def dispatch(_, _, value), do: value\nend",
    )
    .unwrap();
    let exnative_expander::Expansion::Modules { modules, .. } =
        expand_file_from(&forms, file, std::path::Path::new("."), Default::default()).unwrap()
    else {
        panic!("missing Registry module")
    };
    let mut shadow = Exports::default();
    for module in &modules {
        shadow.record(module);
    }
    assert!(shadow.defines_module("Elixir.Registry"));
    let text = r#"defmodule Client do
  def main do
    callback = {Example, Example, [Example]}
    Registry.dispatch(:name, :key, callback)
  end
end"#;
    let normal = lower("client.ex", text, Some(Default::default())).unwrap();
    assert_eq!(
        normal.references[0].receivers,
        BTreeSet::from([(3, 17, "Elixir.Example".into())])
    );
    let compiled = lower("client.ex", text, Some((Default::default(), shadow))).unwrap();
    assert!(compiled.references[0].receivers.is_empty());
}

#[test]
fn returned_requests_distinguish_calls_even_when_the_atoms_are_identical() {
    for (use_site, selected) in [
        (":io.request(copy)", true),
        (":io.request(self(), {:requests, [copy]})", true),
        (":io.requests(self(), [{:requests, [copy]}])", true),
        ("apply(:io, :request, [self(), copy])", true),
        (":io.request(self(), [copy])", false),
        ("Registry.dispatch(:name, :key, copy)", false),
        ("copy", false),
    ] {
        let text = format!(
            r#"defmodule Roles do
  defp make(f, m, data), do: {{:get_until, :unicode, data, m, f, [data]}}
  def main do
    data = make(Example, Example, Example)
    copy = _also = make(Example, Example, Example)
    {{{use_site}, data}}
  end
end"#
        );
        let compiled = lower("roles.ex", &text, Some(Default::default())).unwrap();
        let make = compiled
            .functions
            .iter()
            .find(|f| f.name == "make")
            .unwrap();
        let expected = if selected {
            let line = text.lines().nth(4).unwrap();
            let col = line.find("Example, Example)").unwrap() + 1;
            assert_eq!(make.module_params, [1], "{use_site}");
            assert_eq!(make.literal_params, [0], "{use_site}");
            BTreeSet::from([(5, col, "Elixir.Example".into())])
        } else {
            assert!(make.module_params.is_empty(), "{use_site}");
            assert!(make.literal_params.is_empty(), "{use_site}");
            BTreeSet::new()
        };
        assert_eq!(compiled.references[0].receivers, expected, "{use_site}");
    }
}

#[test]
fn erlang_module_named_via_does_not_turn_the_selector_into_a_directory() {
    let text = r#"defmodule Roles do
  def main, do: dispatch(Example)
  defp dispatch(selector) do
    Registry.dispatch(:name, :key, {:via, selector, []})
  end
end"#;
    let compiled = lower("roles.ex", text, Some(Default::default())).unwrap();
    let f = compiled
        .functions
        .iter()
        .find(|f| f.name == "dispatch")
        .unwrap();
    assert!(f.module_params.is_empty());
    assert_eq!(f.literal_params, [0]);
    assert!(compiled.references[0].receivers.is_empty());
}

#[test]
fn captured_request_uses_the_version_and_arity_at_the_call_site() {
    for (setup, call) in [
        ("", "(&:io.request/2).(self(), request)"),
        ("send_it = &:io.request/2", "send_it.(self(), request)"),
        (
            "owner = :io; copy = owner; send_it = &copy.request/2; copy = Other",
            "send_it.(self(), request)",
        ),
        (
            "read = &:io.request/2; send_it = read; read = &Other.request/2",
            "send_it.(self(), request)",
        ),
        ("send_it = &:io.requests/2", "send_it.(self(), [request])"),
    ] {
        let text = format!(
            "defmodule Roles do\n  def main do\n    request = {{:get_until, :unicode, Example, Example, Example, [Example]}}\n    {setup}\n    {call}\n  end\nend"
        );
        let compiled = lower("roles.ex", &text, Some(Default::default())).unwrap();
        let column = text
            .lines()
            .nth(2)
            .unwrap()
            .find("Example, Example, [")
            .unwrap()
            + 1;
        assert_eq!(
            compiled.references[0].receivers,
            BTreeSet::from([(3, column, "Elixir.Example".into())]),
            "{call}"
        );
    }
    for setup in [
        "send_it = &:io.request/2; send_it = &Other.request/2",
        "send_it = &:io.request/1",
    ] {
        let text = format!(
            "defmodule Roles do\n  def main do\n    request = {{:get_until, :unicode, Example, Example, Example, [Example]}}\n    {setup}\n    send_it.(self(), request)\n  end\nend"
        );
        let compiled = lower("roles.ex", &text, Some(Default::default())).unwrap();
        assert!(compiled.references[0].receivers.is_empty(), "{setup}");
    }
}
