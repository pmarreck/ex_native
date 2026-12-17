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
