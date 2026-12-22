use super::{Term, atom, closures, list, triple};
// The expanded interpolated ~w(...)a maps a unary binary_to_atom
// capture over String.split/1. Preserve the whole input so analysis can
// prove its finite domain before introducing any atoms.
pub(super) fn atom_word_input(args: &[Term]) -> Option<&Term> {
    let [convert, split] = args else { return None };
    let (head, _, values) = triple(split)?;
    let [text] = list(values)? else { return None };
    let (dot, _, receiver) = triple(head)?;
    let [module, method] = list(receiver)? else {
        return None;
    };
    if atom(dot) != Some(".")
        || atom(module) != Some("Elixir.String")
        || atom(method) != Some("split")
    {
        return None;
    }
    let (op, _, capture) = triple(convert)?;
    if atom(op) != Some("&") {
        return None;
    }
    let target = closures::capture_target(list(capture)?).ok()?;
    (atom(target.module?) == Some("erlang") && target.name == "binary_to_atom" && target.arity == 1)
        .then_some(text)
}

#[test]
fn only_atom_words_require_a_finite_domain() {
    let source = r#"defmodule Words do
  def atoms(text), do: ~w(one #{text})a
  def strings(text), do: ~w(one #{text})s
  def chars(text), do: ~w(one #{text})c
end"#;
    let program = super::super::lower("words.ex", source, Some(Default::default())).unwrap();
    let finite: Vec<_> = program
        .functions
        .iter()
        .filter_map(|function| {
            let crate::wire::Implementation::Direct { body, .. } =
                function.implementation.as_ref()?
            else {
                return None;
            };
            matches!(body.node, crate::wire::Node::AtomWords { .. })
                .then_some(function.name.as_str())
        })
        .collect();
    assert_eq!(finite, ["atoms"]);
}
