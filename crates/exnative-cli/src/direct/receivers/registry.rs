use super::{BTreeSet, Parameter, Term, atom, list, triple};

// A whole specification or its final result may be forwarded. Preserve
// the operator at that position without assigning module roles to data.
pub(super) fn selectors(
    specialized: &mut BTreeSet<Parameter>,
    callee: &Parameter,
    spec: &Term,
    param: impl Fn(&Term) -> Option<Parameter>,
) {
    specialized.insert(callee.clone());
    let Some(clauses) = list(spec) else {
        return;
    };
    for clause in clauses {
        if let Some((head, _, fields)) = triple(clause)
            && atom(head) == Some("{}")
            && let Some([_, _, body]) = list(fields)
            && let Some(selector) = list(body).and_then(|items| items.last()).and_then(&param)
        {
            specialized.insert(selector);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::lower;
    #[test]
    fn registry_projections_keep_operators_without_creating_receivers() {
        let text = r#"defmodule Roles do
          def main, do: pass(:jobs, [{{:_, :_, :_}, [], [{:const, Example}]}])
          def pass(name, spec), do: select(spec, name)
          defp select(spec, name), do: Registry.select(name, spec)
        end"#;
        let compiled = lower("roles.ex", text, Some(Default::default())).unwrap();
        for (name, index) in [("pass", 1), ("select", 0)] {
            let function = compiled.functions.iter().find(|f| f.name == name).unwrap();
            assert!(function.module_params.is_empty());
            assert_eq!(function.literal_params, [index]);
        }
        assert!(
            !compiled.references[0]
                .receivers
                .iter()
                .any(|(_, _, name)| name == "Elixir.Example")
        );
    }

    #[test]
    fn only_the_last_body_expression_is_returned() {
        let text = r#"defmodule Roles do
          def main, do: pass(:jobs, :ignored, {:const, :"$1"})
          def pass(name, effect, result) do
            Registry.select(name, [{{:_, :_, :_}, [], [effect, result]}])
          end
        end"#;
        let compiled = lower("roles.ex", text, Some(Default::default())).unwrap();
        let pass = compiled
            .functions
            .iter()
            .find(|f| f.name == "pass")
            .unwrap();
        assert!(pass.module_params.is_empty());
        assert_eq!(pass.literal_params, [2]);
    }
}
