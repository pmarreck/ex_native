//! Native adapters can call helper functions written in Elixir. Compile
//! the helper sources with the same Rust expander as the application.
use super::{Compilation, lower};

pub(super) fn unicode(module: &str, name: &str, arity: usize) -> bool {
    matches!(
        (module, name, arity),
        ("Elixir.List", "to_charlist" | "to_string", 1)
            | ("Elixir.String", "to_charlist", 1)
            | ("Elixir.UnicodeConversionError", "exception", 1)
    )
}

pub(super) fn link(out: &mut Compilation, actor: bool) -> Result<(), String> {
    let mut helpers = Vec::new();
    if actor {
        helpers.extend([
            (
                "binary_device",
                include_str!("../../../../frontend/native_helpers/binary_device.ex"),
            ),
            (
                "standard_output",
                include_str!("../../../../frontend/native_helpers/standard_output.ex"),
            ),
            (
                "standard_input",
                include_str!("../../../../frontend/native_helpers/standard_input.ex"),
            ),
        ]);
    }
    if out.references.iter().any(|file| file.exception_message)
        && !out
            .references
            .iter()
            .any(|file| file.definitions.contains("Elixir.BadArityError"))
    {
        helpers.push((
            "bad_arity_error",
            include_str!("../../../../frontend/native_helpers/bad_arity_error.ex"),
        ));
    }
    if out.references.iter().any(|file| file.unicode_conversion) {
        helpers.push((
            "unicode_error",
            include_str!("../../../../frontend/native_helpers/unicode_error.ex"),
        ));
    }
    for (name, text) in helpers {
        let file = format!("frontend/native_helpers/{name}.ex");
        let mut helper = lower(&file, text, None)?;
        for f in &mut helper.functions {
            f.native_helper = true;
        }
        out.functions.extend(helper.functions);
    }
    Ok(())
}
