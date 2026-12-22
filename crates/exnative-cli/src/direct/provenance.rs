use crate::analysis::Reachability;

/// Check the final reachable definitions, after configuration and dispatch
/// have selected the code that can enter a native or actor program.
pub(crate) fn verify_independent(report: &Reachability) -> Result<(), String> {
    if let Some((source, functions)) = report.original.first_key_value() {
        let function = functions.first().map_or("unknown function", String::as_str);
        return Err(format!(
            "independent frontend reached original code in {function} from {source}"
        ));
    }
    if let Some((function, expansions)) = report.original_macro_expansions.first_key_value() {
        let name = expansions
            .keys()
            .next()
            .map_or("unknown macro", String::as_str);
        return Err(format!(
            "independent frontend reached a stock macro expansion of {name} in {function}"
        ));
    }
    if let Some(function) = report.unmeasured_macro_functions.first() {
        return Err(format!(
            "independent frontend lacks macro provenance for {function}"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::verify_independent;
    use crate::analysis::{FunctionId, Target, analyze};

    #[test]
    fn require_clean_provenance_only_for_reachable_definitions() {
        let text = "defmodule Origin do
          def main, do: called()
          def called, do: 42
          def unused, do: 7
        end";
        for target in [Target::Native, Target::Actor] {
            let mut source =
                super::super::lower("origin.ex", text, Some(Default::default())).unwrap();
            let unused = source
                .functions
                .iter_mut()
                .find(|f| f.name == "unused")
                .unwrap();
            unused.provenance = Some("library:Unused".into());
            unused.original_macro_expansions = None;
            let check = |source: &super::super::Compilation| {
                let program = analyze(
                    &source.functions,
                    &source.project,
                    FunctionId::new("Origin", "main", 0),
                    target,
                )
                .unwrap();
                verify_independent(&program.reachability)
            };
            check(&source).unwrap();
            let called = source
                .functions
                .iter()
                .position(|f| f.name == "called")
                .unwrap();
            for origin in [
                "library:Example",
                "injected:Example",
                "adapted:Example",
                "future:Example",
            ] {
                source.functions[called].provenance = Some(origin.into());
                let error = check(&source).unwrap_err();
                assert!(
                    error.contains("Origin.called/0") && error.contains(origin),
                    "{error}"
                );
            }
            source.functions[called].provenance = None;
            source.functions[called].original_macro_expansions =
                Some([("Kernel.if/2".into(), 1)].into());
            let error = check(&source).unwrap_err();
            assert!(
                error.contains("Origin.called/0") && error.contains("Kernel.if/2"),
                "{error}"
            );
            source.functions[called].original_macro_expansions = None;
            let error = check(&source).unwrap_err();
            assert!(
                error.contains("lacks macro provenance for Origin.called/0"),
                "{error}"
            );
        }
    }
}
