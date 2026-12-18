//! Scripts, as the frontend compiles them (`ExNative.Frontend.Capture`'s
//! `split_script_entry/2` in frontend/capture.exs): a file whose top level
//! holds code beyond module declarations and lexical directives runs that
//! code, so its statements become the body of `__exnative_script__/0` in
//! a module of their own, named by the SHA-256 of the file's path. A file
//! whose one statement calls a function of a module it declares runs that
//! function instead, and needs no wrapper.

use exnative_syntax::term::Term;

use crate::Expanded;
use crate::dispatch;
use crate::meta::{atom, list, triple};
use crate::sha256;

pub(crate) fn wrapper_name(file: &str) -> String {
    format!(
        "Elixir.ExNative.Script.S{}",
        sha256::hex_upper(file.as_bytes())
    )
}

/// The function a script runs: its module and name.
#[derive(Debug, PartialEq)]
pub struct Entry {
    pub module: String,
    pub function: Term,
}

/// `split_script_entry/2`: what the frontend compiles for a file, and the
/// function it runs, if the file is a script.
pub fn split_script_entry(quoted: &Term, file: &str) -> Expanded<(Term, Option<Entry>)> {
    let (metadata, forms) = match triple(quoted) {
        Some((Term::Atom(name), metadata, forms)) if name == "__block__" => (
            metadata.clone(),
            list(forms).map(<[Term]>::to_vec).unwrap_or_default(),
        ),
        Some((_, metadata, _)) => (metadata.clone(), vec![quoted.clone()]),
        None => (Term::list(vec![]), vec![quoted.clone()]),
    };
    let (mut declarations, mut statements, mut executable) = (Vec::new(), Vec::new(), false);
    for form in forms {
        if is_form_of(&form, &["defmodule", "defprotocol", "defimpl"]) {
            declarations.push(form);
        } else if is_form_of(&form, &["alias", "import", "require", "use"]) {
            declarations.push(form.clone());
            statements.push(form);
        } else {
            statements.push(form);
            executable = true;
        }
    }
    if !executable || !matches!(extension(file), ".ex" | ".exs" | ".exn") {
        return Ok((quoted.clone(), None));
    }
    script_compilation(declarations, statements, metadata, file)
}

/// `script_compilation/4`.
fn script_compilation(
    declarations: Vec<Term>,
    statements: Vec<Term>,
    metadata: Term,
    file: &str,
) -> Expanded<(Term, Option<Entry>)> {
    if let [statement] = statements.as_slice()
        && let Some((
            dot,
            _,
            Term::List {
                items: args,
                tail: None,
            },
        )) = triple(statement)
        && args.is_empty()
        && let Some((Term::Atom(dot_name), _, dot_args)) = triple(dot)
        && dot_name == "."
        && let Some([alias, name]) = list(dot_args)
        && let Some(module) = static_alias(alias)?
        && declarations.iter().any(|form| declares(form, &module))
    {
        let entry = Entry {
            module,
            function: name.clone(),
        };
        return Ok((
            Term::call(Term::atom("__block__"), metadata, Term::list(declarations)),
            Some(entry),
        ));
    }
    Ok(script_wrapper(declarations, statements, metadata, file))
}

/// `script_wrapper/4`: the statements as the body of
/// `__exnative_script__/0` in `ExNative.Script.S` and the hex SHA-256 of
/// the file's path.
fn script_wrapper(
    mut declarations: Vec<Term>,
    statements: Vec<Term>,
    metadata: Term,
    file: &str,
) -> (Term, Option<Entry>) {
    let module = wrapper_name(file);
    let do_block = |body: Term| Term::list(vec![Term::Tuple(vec![Term::atom("do"), body])]);
    let body = Term::call(
        Term::atom("__block__"),
        metadata.clone(),
        Term::list(statements),
    );
    let head = Term::call(
        Term::atom("__exnative_script__"),
        metadata.clone(),
        Term::list(vec![]),
    );
    let def = Term::call(
        Term::atom("def"),
        metadata.clone(),
        Term::list(vec![head, do_block(body)]),
    );
    let wrapper = Term::call(
        Term::atom("defmodule"),
        metadata.clone(),
        Term::list(vec![Term::atom(&module), do_block(def)]),
    );
    declarations.push(wrapper);
    let compilation = Term::call(Term::atom("__block__"), metadata, Term::list(declarations));
    let entry = Entry {
        module,
        function: Term::atom("__exnative_script__"),
    };
    (compilation, Some(entry))
}

/// `module_declaration?/1` and `lexical_directive?/1`: a three-element
/// form whose first element is one of `kinds`.
fn is_form_of(form: &Term, kinds: &[&str]) -> bool {
    matches!(triple(form), Some((Term::Atom(kind), _, _)) if kinds.contains(&kind.as_str()))
}

/// Whether `form` is `defmodule` of `module` named by a static alias.
fn declares(form: &Term, module: &str) -> bool {
    let Some((Term::Atom(kind), _, args)) = triple(form) else {
        return false;
    };
    match list(args) {
        Some([declared, _]) if kind == "defmodule" => {
            matches!(static_alias(declared), Ok(Some(declared)) if declared == module)
        }
        _ => false,
    }
}

/// `static_alias/1`: the module an alias of atoms names, or `None`.
fn static_alias(alias: &Term) -> Expanded<Option<String>> {
    match triple(alias) {
        Some((Term::Atom(name), _, parts)) if name == "__aliases__" => match list(parts) {
            Some(parts) if parts.iter().all(|part| atom(part).is_some()) => {
                dispatch::concat(parts).map(Some)
            }
            _ => Ok(None),
        },
        _ => Ok(None),
    }
}

/// `Path.extname/1`: the extension of the path's last component, with its
/// dot, or the empty string.
fn extension(file: &str) -> &str {
    let name = file.rsplit('/').next().unwrap_or(file);
    name.rfind('.').map_or("", |dot| &name[dot..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(name: &str, args: Vec<Term>) -> Term {
        Term::call(Term::atom(name), Term::list(vec![]), Term::list(args))
    }

    fn alias(name: &str) -> Term {
        call("__aliases__", vec![Term::atom(name)])
    }

    fn defmodule(name: &str) -> Term {
        let body = Term::list(vec![Term::Tuple(vec![Term::atom("do"), Term::atom("nil")])]);
        call("defmodule", vec![alias(name), body])
    }

    fn remote(module: &str, function: &str) -> Term {
        let dot = call(".", vec![alias(module), Term::atom(function)]);
        Term::call(dot, Term::list(vec![]), Term::list(vec![]))
    }

    #[test]
    fn leaves_files_of_declarations_alone() {
        let quoted = call(
            "__block__",
            vec![defmodule("A"), call("alias", vec![alias("B")])],
        );
        assert_eq!(
            split_script_entry(&quoted, "a.exs").unwrap(),
            (quoted, None)
        );
    }

    #[test]
    fn leaves_other_extensions_alone() {
        let quoted = call("__block__", vec![defmodule("A"), remote("IO", "puts")]);
        assert_eq!(
            split_script_entry(&quoted, "a.txt").unwrap(),
            (quoted, None)
        );
    }

    #[test]
    fn runs_a_declared_module_s_function_without_a_wrapper() {
        let quoted = call("__block__", vec![defmodule("A"), remote("A", "main")]);
        let (compilation, entry) = split_script_entry(&quoted, "a.exs").unwrap();
        assert_eq!(compilation, call("__block__", vec![defmodule("A")]));
        let expected = Entry {
            module: "Elixir.A".into(),
            function: Term::atom("main"),
        };
        assert_eq!(entry, Some(expected));
    }

    #[test]
    fn wraps_statements_in_a_module_named_by_the_path() {
        let directive = call("alias", vec![alias("B")]);
        let quoted = call(
            "__block__",
            vec![defmodule("A"), directive.clone(), remote("B", "run")],
        );
        let (compilation, entry) = split_script_entry(&quoted, "m2/math/oracle.exs").unwrap();
        let module = "Elixir.ExNative.Script.SEB022691F8CB3A6F31C718BFB866942766A24A26E03374FB748372BBE0B95B65";
        let do_block = |body| Term::list(vec![Term::Tuple(vec![Term::atom("do"), body])]);
        let body = call("__block__", vec![directive.clone(), remote("B", "run")]);
        let def = call(
            "def",
            vec![call("__exnative_script__", vec![]), do_block(body)],
        );
        let wrapper = call("defmodule", vec![Term::atom(module), do_block(def)]);
        assert_eq!(
            compilation,
            call("__block__", vec![defmodule("A"), directive, wrapper])
        );
        assert_eq!(entry.map(|entry| entry.module), Some(module.to_owned()));
    }
}
