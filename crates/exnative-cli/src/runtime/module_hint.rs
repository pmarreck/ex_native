fn missing_module_hint(module: &str, function: &str, arity: usize) -> Option<String> {
    if AVAILABLE_MODULES.binary_search(&module).is_ok() {
        return None;
    }
    // The inventory is sorted by the original atom and contains public
    // functions only. Loading the candidates is unnecessary for a report.
    let suffix = module.trim_start_matches("Elixir.");
    let mut hints = String::new();
    for &(candidate, _, _) in SUGGESTED_EXPORTS.iter().filter(|&&(name, fun, count)| {
        function == fun && arity == count &&
            (name.eq_ignore_ascii_case(module) || name.ends_with(suffix))
    }).take(5) {
        hints.push_str(&format!("\n      * {}.{}/{arity}", inspect_atom(candidate), atom_function_name(function)));
    }
    if hints.is_empty() {
        return None;
    }
    let name = inspect_atom(module);
    Some(format!("** (UndefinedFunctionError) function {name}.{}/{arity} is undefined (module {name} is not available). Did you mean:\n{hints}\n", atom_function_name(function)))
}
