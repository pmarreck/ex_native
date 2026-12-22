use super::lower;
use crate::analysis::{FunctionId, Target, Type, analyze};
use crate::shapes::Shape;

#[test]
fn call_order_preserves_atom_returns_without_specializing_identity() {
    crate::compiler_stack::with_compiler_stack(|| {
        for (a, b) in [("left", "right"), ("right", "left")] {
            let text = format!(
                r#"defmodule Atoms do
  defp identity(value), do: value
  defp first, do: :{a}
  defp second, do: :{b}
  def main do
    {{identity(first()), identity(second()), first(), second(), Atoms, :"Elixir.Atoms"}}
  end
end"#
            );
            let source = lower("atoms.ex", &text, Some(Default::default())).unwrap();
            let entry = FunctionId::new("Atoms", "main", 0);
            let mut program = analyze(
                &source.functions,
                &source.project,
                entry.clone(),
                Target::Native,
            )
            .unwrap();
            let identity = &program.functions[&FunctionId::new("Atoms", "identity", 1)];
            assert_eq!(
                program
                    .functions
                    .values()
                    .filter(|f| f.origin.name == "identity")
                    .count(),
                1
            );
            let any = Type::ATOM.canonical_key();
            assert_eq!(identity.params[0].1.canonical_key(), any);
            assert_eq!(identity.body.ty.canonical_key(), any);
            let left = program.shapes.atom(a);
            let right = program.shapes.atom(b);
            let module = program.shapes.atom("Elixir.Atoms");
            let result = program.functions[&entry].body.ty;
            let Some(Shape::Tuple(items)) = program.shapes.get(result) else {
                panic!("expected a result tuple");
            };
            let expected = [Type::ATOM, Type::ATOM, left, right, module, module];
            assert_eq!(items.len(), expected.len());
            for (&item, expected) in items.iter().zip(expected) {
                assert_eq!(item.canonical_key(), expected.canonical_key());
                assert!(program.shapes.same_repr(item, Type::ATOM));
            }
        }
    });
}

#[test]
fn walk_visits_source_and_synthesized_atoms_inside_nested_tuples() {
    use crate::analysis::ExprKind;
    crate::compiler_stack::with_compiler_stack(|| {
        let text = r#"defmodule Atoms do
  def main do
    {:outer, {Atoms, :"Elixir.Atoms", :erlang.node(), :erlang.is_alive()}, :last}
  end
end"#;
        let source = lower("atoms.ex", text, Some(Default::default())).unwrap();
        let entry = FunctionId::new("Atoms", "main", 0);
        let mut program = analyze(
            &source.functions,
            &source.project,
            entry.clone(),
            Target::Native,
        )
        .unwrap();
        let mut names = Vec::new();
        program.functions[&entry].body.walk(&mut |expression| {
            if let ExprKind::Atom(name) = &expression.kind {
                let expected = program.shapes.atom(name);
                assert_eq!(
                    expression.ty.canonical_key(),
                    expected.canonical_key(),
                    "{name}"
                );
                names.push(name.as_str());
            }
        });
        assert_eq!(
            names,
            [
                "outer",
                "Elixir.Atoms",
                "Elixir.Atoms",
                "nonode@nohost",
                "false",
                "last"
            ]
        );
    });
}

#[test]
fn error_handlers_unpack_each_runtime_layout_once() {
    use crate::analysis::{CatchReason, ExprKind, RawErrorKind};
    crate::compiler_stack::with_compiler_stack(|| {
        let text = r#"defmodule Faults do
  def main, do: {run(:a), run(:b), run(:c)}
  defp run(mode) do
    try do
      case mode do
        :a -> :erlang.error({:fault, :left})
        :b -> :erlang.error({:fault, :right})
        _ -> :erlang.error(:other)
      end
    catch
      :error, reason -> reason
    end
  end
end"#;
        let source = lower("faults.ex", text, Some(Default::default())).unwrap();
        for target in [Target::Native, Target::Actor] {
            let program = analyze(
                &source.functions,
                &source.project,
                FunctionId::new("Faults", "main", 0),
                target,
            )
            .unwrap();
            let mut counts = Vec::new();
            for function in program.functions.values() {
                function.body.walk(&mut |expr| {
                    if let ExprKind::TryHandle { caught, .. } = &expr.kind {
                        for (reason, _) in caught {
                            if let CatchReason::Error(layout) = reason {
                                counts.push(
                                    layout
                                        .variants
                                        .iter()
                                        .filter(|(kind, _)| matches!(kind, RawErrorKind::Term(_)))
                                        .count(),
                                );
                            }
                        }
                    }
                });
            }
            assert_eq!(counts, [2], "one tuple arm and one atom arm");
        }
    });
}

#[test]
fn absent_literal_uses_the_same_direct_lookup_as_a_stored_atom() {
    crate::compiler_stack::with_compiler_stack(|| {
        let text = r#"defmodule Lookup do
  def main do
    keys = %{1 => :integer, 1.0 => :float, :stored => nil}
    {:maps.get(:absent, keys, :missing), :maps.get(:stored, keys, :missing)}
  end
end"#;
        let source = lower("lookup.ex", text, Some(Default::default())).unwrap();
        let program = analyze(
            &source.functions,
            &source.project,
            FunctionId::new("Lookup", "main", 0),
            Target::Native,
        )
        .unwrap();
        let directory = crate::test_support::sandbox();
        crate::emit::package(
            &program,
            directory.path(),
            false,
            Default::default(),
            Default::default(),
            Default::default(),
            None,
        )
        .unwrap();
        let rust = std::fs::read_to_string(directory.path().join("src/main.rs")).unwrap();
        // Both queries fit the atom variant. Scanning and encoding every
        // stored candidate makes an absent key linear in the map size.
        assert_eq!(rust.matches("_map.get(").count(), 2);
        assert!(!rust.contains("let needle = KeyEncoding"));
    });
}
