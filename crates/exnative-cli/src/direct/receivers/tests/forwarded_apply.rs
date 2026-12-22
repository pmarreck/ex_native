use super::{BTreeSet, lower};

#[test]
fn forwarded_apply_lists_select_arity_without_marking_data_as_modules() {
    let text = r#"defmodule Roles do
          def main, do: pass(Example, Example, [Example], [Example])
          def pass(owner, operation, args, data), do: {forward(args, owner, operation), data}
          defp forward(args, owner, operation), do: apply(owner, operation, args)
        end"#;
    let compiled = lower("roles.ex", text, Some(Default::default())).unwrap();
    let pass = compiled
        .functions
        .iter()
        .find(|f| f.name == "pass")
        .unwrap();
    assert_eq!(pass.module_params, [0]);
    assert_eq!(pass.literal_params, [1]);
    assert_eq!(pass.apply_args, [2]);
    assert_eq!(
        compiled.references[0].receivers,
        BTreeSet::from([(2, 30, "Elixir.Example".into())])
    );
}

#[test]
fn link_forwarded_erlang_modules_only_in_receiver_positions() {
    let compiled = lower(
        "dispatch.ex",
        r#"defmodule Dispatch do
          def main, do: pass(:lists, :reverse, [[1, 2]], :proplists)
          def pass(m, f, a, data), do: {apply(m, f, a), data}
        end"#,
        Some(Default::default()),
    )
    .unwrap();
    let refs = &compiled.references[0];
    assert!(refs.linked_modules.contains("lists"));
    assert!(!refs.linked_modules.contains("proplists"));
    assert!(refs.receivers.is_empty());
}

#[test]
fn a_project_apply_does_not_select_an_argument_list() {
    let compiled = lower(
        "ordinary.ex",
        r#"defmodule Local do
          def apply(a, b, c), do: {a, b, c}
          def pass(a, b, c), do: Local.apply(a, b, c)
        end"#,
        Some(Default::default()),
    )
    .unwrap();
    let pass = compiled
        .functions
        .iter()
        .find(|f| f.name == "pass")
        .unwrap();
    assert!(pass.apply_args.is_empty());
    assert!(pass.module_params.is_empty());
}
