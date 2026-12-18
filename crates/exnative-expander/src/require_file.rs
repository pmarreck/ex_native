//! `Code.require_file/2` at a file's top level, ExNative's own, written
//! from its documentation: the file it names, relative to the directory
//! given, compiles before what follows it in the requiring file, and its
//! modules are loaded for the modules after it.
//!
//! The expander reads no file itself: the caller lets it read those its
//! loader gives (`Loader`), by the path the requiring file resolves, as
//! `Path.expand/2` does. The required file expands in an environment of
//! its own; its modules join the modules loaded, not those the requiring
//! file defines. A file the loader does not give, one that does not
//! parse, that warns, that Elixir rejects or whose module the expander
//! does not expand, and one required again while it is being required,
//! stop the expander.

use std::rc::Rc;

use exnative_syntax::parse::{Options, string_to_quoted};
use exnative_syntax::term::Term;

use crate::definitions::{ExpandedModule, Expansion, expand_in};
use crate::meta::{atom, list, triple};
use crate::state::Env;
use crate::{Expanded, Stop, unsupported};

/// Whether a top-level form calls `Code.require_file`, as written.
pub(crate) fn is_require(form: &Term) -> bool {
    let Some((dot, _, _)) = triple(form) else {
        return false;
    };
    let Some((Term::Atom(name), _, parts)) = triple(dot) else {
        return false;
    };
    let Some([receiver, Term::Atom(function)]) = list(parts) else {
        return false;
    };
    let code = match triple(receiver) {
        Some((Term::Atom(aliases), _, names)) if aliases == "__aliases__" => {
            matches!(list(names), Some([Term::Atom(only)]) if only == "Code")
        }
        _ => atom(receiver) == Some("Elixir.Code"),
    };
    name == "." && code && function == "require_file"
}

/// The path the expanded call `Code.require_file(file, relative_to)`
/// requires, when both are strings.
pub(crate) fn required_path(expanded: &Term) -> Expanded<String> {
    let Some((dot, _, args)) = triple(expanded) else {
        return unsupported("Code.require_file of another shape");
    };
    let receiver = triple(dot)
        .and_then(|(_, _, parts)| list(parts))
        .and_then(|parts| parts.first())
        .and_then(atom);
    if receiver != Some("Elixir.Code") {
        return unsupported("Code.require_file through an alias of another module");
    }
    match list(args) {
        Some([Term::Binary(file), Term::Binary(relative_to)]) => {
            let (Ok(file), Ok(relative_to)) =
                (std::str::from_utf8(file), std::str::from_utf8(relative_to))
            else {
                return unsupported("Code.require_file of a path that is not UTF-8");
            };
            expand_path(file, relative_to).ok_or_else(|| {
                Stop::Unsupported("Code.require_file of a path above its root".into())
            })
        }
        _ => unsupported("Code.require_file of other than two strings"),
    }
}

/// `Path.expand(file, relative_to)` for the paths a file names: `file`
/// itself when absolute, else joined to `relative_to`, each `.` dropped
/// and each `..` taking off the name before it. `None` for a relative
/// path that climbs above its start.
fn expand_path(file: &str, relative_to: &str) -> Option<String> {
    let joined = if file.starts_with('/') {
        file.to_owned()
    } else {
        format!("{relative_to}/{file}")
    };
    let absolute = joined.starts_with('/');
    let mut names: Vec<&str> = Vec::new();
    for name in joined.split('/') {
        match name {
            "" | "." => {}
            ".." => {
                if names.pop().is_none() && !absolute {
                    return None;
                }
            }
            name => names.push(name),
        }
    }
    let path = names.join("/");
    Some(if absolute { format!("/{path}") } else { path })
}

/// The modules of the file at `path`, which `e`'s loader reads, expanded
/// as a file of their own.
pub(crate) fn require(path: &str, e: &Env) -> Expanded<Vec<ExpandedModule>> {
    let Some(loader) = &e.loader else {
        return unsupported("Code.require_file, with no loader for the file");
    };
    if e.requiring.iter().any(|requiring| requiring == path) {
        return unsupported("a file required while it is being required");
    }
    let Some(source) = (loader.0)(path) else {
        return unsupported(format!(
            "Code.require_file of {path}, which the loader does not give"
        ));
    };
    let options = Options {
        columns: true,
        token_metadata: false,
    };
    let forms = string_to_quoted(&source, path, options).map_err(|error| {
        Stop::Unsupported(format!("a required file that does not parse: {error:?}"))
    })?;
    let mut required = Env::new(path);
    required.loader = e.loader.clone();
    required.library = e.library.clone();
    let mut requiring = e.requiring.as_ref().clone();
    requiring.push(path.to_owned());
    required.requiring = Rc::new(requiring);
    match expand_in(&forms, required)? {
        Expansion::Modules {
            modules, warnings, ..
        } if warnings.list.is_empty() && warnings.missing_require.is_empty() => {
            if modules.iter().any(|module| module.payload.is_err()) {
                return unsupported("a required file with a module the expander does not expand");
            }
            Ok(modules)
        }
        Expansion::Modules { .. } => unsupported("a required file that warns"),
        Expansion::Rejected(_) => unsupported("a required file Elixir rejects"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_expand_from_the_directory_given() {
        let expand = |file, dir| expand_path(file, dir);
        assert_eq!(
            expand("../kernel_conditionals.exs", "frontend/stdlib").as_deref(),
            Some("frontend/kernel_conditionals.exs")
        );
        assert_eq!(
            expand("../../a.exs", "frontend/stdlib/erlang").as_deref(),
            Some("frontend/a.exs")
        );
        assert_eq!(expand("./b/c.exs", "a").as_deref(), Some("a/b/c.exs"));
        assert_eq!(expand("/x/y.exs", "a").as_deref(), Some("/x/y.exs"));
        assert_eq!(expand("../../x.exs", "/a").as_deref(), Some("/x.exs"));
        assert_eq!(expand("../../x.exs", "a"), None);
    }

    #[test]
    fn only_a_call_of_code_require_file_requires() {
        let aliases = |name: &str| {
            Term::call(
                Term::atom("__aliases__"),
                Term::list(vec![]),
                Term::list(vec![Term::atom(name)]),
            )
        };
        let call = |receiver: Term, function: &str| {
            let dot = Term::call(
                Term::atom("."),
                Term::list(vec![]),
                Term::list(vec![receiver, Term::atom(function)]),
            );
            Term::call(dot, Term::list(vec![]), Term::list(vec![]))
        };
        assert!(is_require(&call(aliases("Code"), "require_file")));
        assert!(is_require(&call(Term::atom("Elixir.Code"), "require_file")));
        assert!(!is_require(&call(aliases("Code"), "compile_file")));
        assert!(!is_require(&call(aliases("Other"), "require_file")));
    }

    #[test]
    fn without_a_loader_a_require_stops() {
        assert!(require("a.exs", &Env::new("b.ex")).is_err());
    }
}
