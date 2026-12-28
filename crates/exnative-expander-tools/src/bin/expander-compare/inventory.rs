//! Elixir's diagnostics against the expander's: every error and warning
//! pinned Elixir's source words for its expansion, as a module and a
//! reason, is one the expander gives or a line of --unbuilt says why not.
//! The rejection and warning coverage (rejects.rs, warned.rs) start from
//! the expander's own reasons, so without this a diagnostic the expander
//! never built would go unnoticed.
//!
//! Elixir's diagnostics are the reasons, the first atom of the term, of
//! the format_error/1 clauses of every Erlang module under
//! lib/elixir/src but elixir_tokenizer, whose errors the parser's own
//! comparison covers, and of the format_error/1, `format_diagnostic/1`
//! and `format_warning/1` clauses of Module.Types, of the type checker's
//! modules under lib/module/types and of Module.Behaviour, which check a
//! module once it is expanded.
//!
//! The expander gives a warning's reason when its warnings name the same
//! module and reason, and an error's when its source rejects for that
//! reason (`rejects::source_reasons`). An error names no module, so where
//! several of Elixir's modules give the reason, --unbuilt must list every
//! one but the module the expander builds it for, or `SHARED_ERRORS` name
//! the modules it builds it for.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use exnative_expander::warnings::Reason;

use crate::rejects;

/// A diagnostic: the module that words it and its reason.
type Diagnostic = (String, String);

/// The error reasons the expander gives for more than one of Elixir's
/// modules, with those modules: `undefined_function` for elixir_expand's
/// local call outside a function (calls.rs) and for the type checker's
/// local call that nothing defines (undefined.rs), and a missing
/// module load callback (definitions/payload.rs).
const SHARED_ERRORS: &[(&str, &[&str])] = &[(
    "undefined_function",
    &["Module.Types", "elixir_expand", "elixir_module"],
)];

/// What the check found, for the summary line.
#[derive(Default)]
pub struct Counts {
    pub diagnostics: usize,
    pub built: usize,
    pub unbuilt: usize,
}

/// Checks the expander's diagnostics against pinned Elixir's, pushing a
/// line to `failures` for each disagreement.
pub fn check(elixir: &Path, source: &Path, unbuilt: &Path, failures: &mut Vec<String>) -> Counts {
    let diagnostics = match elixir_diagnostics(elixir, failures) {
        Ok(diagnostics) => diagnostics,
        Err(message) => {
            failures.push(message);
            return Counts::default();
        }
    };
    let errors = match rejects::source_reasons(source) {
        Ok((reasons, _)) => reasons,
        Err(message) => {
            failures.push(message);
            return Counts::default();
        }
    };
    let listed = match read_unbuilt(unbuilt, failures) {
        Ok(listed) => listed,
        Err(message) => {
            failures.push(message);
            return Counts::default();
        }
    };
    let file = unbuilt.display();
    // A warning's emitter is the module's atom, `Elixir.Module.Types` for
    // an Elixir module, which the inventory names as its source does.
    let warned: BTreeSet<Diagnostic> = Reason::ALL
        .iter()
        .map(|reason| {
            let emitter = reason.emitter();
            let module = emitter.strip_prefix("Elixir.").unwrap_or(emitter);
            (module.to_owned(), reason.name().to_owned())
        })
        .collect();
    let mut modules: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (module, reason) in &diagnostics {
        modules.entry(reason).or_default().push(module);
    }
    // The module each error reason the expander gives is attributed to:
    // the one of Elixir's modules giving it that --unbuilt does not list.
    let mut attributed: BTreeSet<Diagnostic> = BTreeSet::new();
    for reason in &errors {
        let Some(givers) = modules.get(reason.as_str()) else {
            failures.push(format!(
                "the expander rejects for {reason}, which no module of pinned Elixir's source gives"
            ));
            continue;
        };
        let unlisted: Vec<&str> = givers
            .iter()
            .copied()
            .filter(|module| !listed.contains_key(&(module.to_string(), reason.clone())))
            .collect();
        if let Some((_, declared)) = SHARED_ERRORS.iter().find(|(name, _)| name == reason) {
            for module in *declared {
                if !givers.contains(module) {
                    failures.push(format!(
                        "SHARED_ERRORS names {module} for {reason}, which {module} does not give"
                    ));
                } else if !unlisted.contains(module) {
                    failures.push(format!(
                        "{file} lists {module} {reason}, which SHARED_ERRORS says the expander builds"
                    ));
                }
                attributed.insert((module.to_string(), reason.clone()));
            }
            for module in unlisted.iter().filter(|module| !declared.contains(module)) {
                failures.push(format!(
                    "{module} gives {reason}, which the expander rejects for: {file} must list it or SHARED_ERRORS name it"
                ));
            }
            continue;
        }
        match unlisted.as_slice() {
            [module] => {
                attributed.insert((module.to_string(), reason.clone()));
            }
            [] => failures.push(format!(
                "{file} lists every module that gives {reason}, which the expander rejects for"
            )),
            several => failures.push(format!(
                "{} all give {reason}, which the expander rejects for: {file} must list each but the one it builds",
                several.join(", ")
            )),
        }
    }
    for (emitter, name) in &warned {
        if !diagnostics.contains(&(emitter.clone(), name.clone())) {
            failures.push(format!(
                "the expander warns for {name} of {emitter}, which pinned Elixir's source does not give"
            ));
        }
    }
    let mut counts = Counts {
        diagnostics: diagnostics.len(),
        ..Counts::default()
    };
    for diagnostic in &diagnostics {
        let built = warned.contains(diagnostic) || attributed.contains(diagnostic);
        let (module, reason) = diagnostic;
        match (built, listed.contains_key(diagnostic)) {
            (true, true) => failures.push(format!(
                "{file} lists {module} {reason}, which the expander gives"
            )),
            (true, false) => counts.built += 1,
            (false, true) => counts.unbuilt += 1,
            (false, false) => failures.push(format!(
                "{module} gives {reason}, which the expander neither gives nor lists in {file}"
            )),
        }
    }
    for (module, reason) in listed.keys() {
        if !diagnostics.contains(&(module.clone(), reason.clone())) {
            failures.push(format!(
                "{file} lists {module} {reason}, which pinned Elixir's source does not give"
            ));
        }
    }
    counts
}

/// The lines of --unbuilt, `MODULE REASON why`, sorted and each saying
/// why; `#` begins a comment line.
fn read_unbuilt(
    path: &Path,
    failures: &mut Vec<String>,
) -> Result<BTreeMap<Diagnostic, String>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let mut listed = BTreeMap::new();
    let mut previous: Option<&str> = None;
    for line in text
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let mut fields = line.splitn(3, ' ');
        let (module, reason, why) = (fields.next(), fields.next(), fields.next());
        let (Some(module), Some(reason), Some(why)) = (module, reason, why) else {
            failures.push(format!(
                "{}: `{line}` is not MODULE REASON why",
                path.display()
            ));
            continue;
        };
        if why.trim().is_empty() {
            failures.push(format!("{}: {module} {reason} says no why", path.display()));
        }
        if previous.is_some_and(|previous| previous >= line) {
            failures.push(format!(
                "{}: `{line}` is out of order or repeated",
                path.display()
            ));
        }
        previous = Some(line);
        listed.insert((module.to_owned(), reason.to_owned()), why.to_owned());
    }
    Ok(listed)
}

/// The clause heads that word an Elixir module's diagnostics.
const ELIXIR_HEADS: [&str; 3] = [
    "def format_error(",
    "def format_diagnostic(",
    "defp format_warning(",
];

/// Pinned Elixir's diagnostics under `elixir`, its source's root. A file
/// that defines a diagnostic function the scan reads no reason from is a
/// failure, as its clauses would have changed shape.
fn elixir_diagnostics(
    elixir: &Path,
    failures: &mut Vec<String>,
) -> Result<BTreeSet<Diagnostic>, String> {
    let mut diagnostics = BTreeSet::new();
    let src = elixir.join("lib/elixir/src");
    for path in files(&src, "erl")? {
        let module = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        if module == "elixir_tokenizer" {
            continue;
        }
        let text = read(&path)?;
        let reasons: Vec<String> = text.lines().filter_map(erlang_reason).collect();
        if reasons.is_empty() && text.lines().any(|line| line.starts_with("format_error(")) {
            failures.push(format!(
                "{} gives no diagnostic the scan can read",
                path.display()
            ));
        }
        diagnostics.extend(reasons.into_iter().map(|reason| (module.clone(), reason)));
    }
    let lib = elixir.join("lib/elixir/lib/module");
    let mut paths = vec![lib.join("types.ex"), lib.join("behaviour.ex")];
    paths.extend(files(&lib.join("types"), "ex")?);
    for path in paths {
        let text = read(&path)?;
        let Some(module) = text.lines().find_map(|line| {
            line.strip_prefix("defmodule ")?
                .strip_suffix(" do")
                .map(str::to_owned)
        }) else {
            return Err(format!("{} defines no module", path.display()));
        };
        let reasons: Vec<String> = text.lines().filter_map(elixir_reason).collect();
        let defines = ELIXIR_HEADS.iter().any(|head| text.contains(head));
        if defines && reasons.is_empty() {
            failures.push(format!(
                "{} gives no diagnostic the scan can read",
                path.display()
            ));
        }
        diagnostics.extend(reasons.into_iter().map(|reason| (module.clone(), reason)));
    }
    Ok(diagnostics)
}

/// The files with `extension` directly in `directory`, sorted.
fn files(directory: &Path, extension: &str) -> Result<Vec<std::path::PathBuf>, String> {
    let entries = std::fs::read_dir(directory)
        .map_err(|error| format!("cannot read {}: {error}", directory.display()))?;
    let mut paths: Vec<_> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|found| found == extension))
        .collect();
    paths.sort();
    Ok(paths)
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))
}

/// The reason of an Erlang format_error/1 clause head beginning a line:
/// `format_error(reason)`, `format_error({reason, ...})` or a quoted atom.
fn erlang_reason(line: &str) -> Option<String> {
    let rest = line.strip_prefix("format_error(")?;
    let rest = rest.strip_prefix('{').unwrap_or(rest);
    match rest.strip_prefix('\'') {
        Some(quoted) => quoted.split_once('\'').map(|(atom, _)| atom.to_owned()),
        None => atom(rest),
    }
}

/// The reason of an Elixir diagnostic clause head:
/// `def format_error({:reason, ...})`, `def format_diagnostic(:reason)` or
/// `defp format_warning({:reason, ...})`.
fn elixir_reason(line: &str) -> Option<String> {
    let line = line.trim_start();
    let rest = ELIXIR_HEADS
        .iter()
        .find_map(|head| line.strip_prefix(head))?;
    let rest = rest.strip_prefix('{').unwrap_or(rest);
    atom(rest.strip_prefix(':')?)
}

/// The unquoted atom `text` begins with.
fn atom(text: &str) -> Option<String> {
    let first = text.chars().next()?;
    if !(first.is_ascii_lowercase() || first == '_') {
        return None;
    }
    Some(
        text.chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn erlang_heads_give_their_reasons() {
        let heads = [
            "format_error({undefined_var, Name, Kind}) ->",
            "format_error(unbound_underscore) ->",
            "format_error('__cursor__') ->",
            "format_error({'__info__', Kind}) ->",
            "  format_error(nested) ->",
            "format_error(Reason) ->",
            "other(x) ->",
        ];
        let reasons: Vec<Option<String>> = heads.iter().map(|head| erlang_reason(head)).collect();
        assert_eq!(
            reasons,
            [
                Some("undefined_var".to_owned()),
                Some("unbound_underscore".to_owned()),
                Some("__cursor__".to_owned()),
                Some("__info__".to_owned()),
                None,
                None,
                None,
            ]
        );
    }

    #[test]
    fn elixir_heads_give_their_reasons() {
        let heads = [
            "  def format_error({:unused_def, {name, arity}, :defp}),",
            "  def format_diagnostic({:badkey, type, key, expr, context}) do",
            "  defp format_warning({:missing_impl, callback, kind, behaviour}) do",
            "  def format_error(:atom_only),",
            "  def format_diagnostic(warning) do",
            "  def format_other({:x}) do",
        ];
        let reasons: Vec<Option<String>> = heads.iter().map(|head| elixir_reason(head)).collect();
        assert_eq!(
            reasons,
            [
                Some("unused_def".to_owned()),
                Some("badkey".to_owned()),
                Some("missing_impl".to_owned()),
                Some("atom_only".to_owned()),
                None,
                None,
            ]
        );
    }
}
