// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_def.erl.

//! A module's functions as `elixir_def` stores them: each `def` and `defp`
//! clause expanded and kept under its name and arity, and the warnings of
//! a clause apart from the others of its function.

use std::collections::BTreeMap;

use exnative_syntax::term::Term;

use crate::clauses::{def, extract_guards};
use crate::defaults;
use crate::meta::{self, atom, get, list, triple};
use crate::quoted;
use crate::state::{Env, ExState};
use crate::warnings::{Reason, file_warn_in_file};
use crate::{Expanded, file_error, module_error, unsupported, worded};

/// A definition as `elixir_def` stores it: its kind, the metadata of its
/// first clause, and its expanded clauses.
pub(crate) struct Definition {
    pub(crate) kind: String,
    pub(crate) meta: Term,
    pub(crate) clauses: Vec<Term>,
}

/// A module's definitions under their names and arities, in Erlang's
/// order of the names, and the one stored last (`?last_def`), which a
/// later clause of another definition comes apart from.
#[derive(Default)]
pub(crate) struct Definitions {
    pub(crate) stored: BTreeMap<(String, usize), Definition>,
    last: Option<(String, usize)>,
}

/// What a form is, for an unsupported one.
pub(crate) fn describe(form: &Term) -> String {
    match triple(form) {
        Some((Term::Atom(name), _, args)) => match list(args) {
            Some(args) => format!("{name}/{}", args.len()),
            None => format!("variable {name}"),
        },
        _ => "that is not a call".to_owned(),
    }
}

/// The message of `{invalid_function_head, Prefix}`.
fn function_head(prefix: &str) -> String {
    format!(
        "{prefix} are not allowed in function head, only variables and default arguments (using \\\\)\n\nIf you did not intend to define a function head, make sure your function definition has the proper syntax by wrapping the arguments in parentheses and using the do keyword accordingly:\n\n    def add(a, b), do: a + b\n\n    def add(a, b) do\n      a + b\n    end\n"
    )
}

/// `assert_no_aliases_name/4` and `assert_valid_name/5`, before the
/// clauses expand: a name written as an alias, or a function Elixir or
/// Erlang defines in every module, rejects the file at the definition.
fn assert_valid_name(kind: &str, name: &str, args: &[Term], meta: &Term) -> Expanded<()> {
    match (name, args) {
        ("__aliases__", [Term::Atom(alias)]) => {
            let message = format!(
                "function names should start with lowercase characters or underscore, invalid name {alias}"
            );
            file_error(meta, worded("no_alias", message))
        }
        ("__info__", [_]) => {
            let message =
                format!("cannot define {kind} __info__/1 as it is automatically defined by Elixir");
            file_error(meta, worded("__info__", message))
        }
        ("module_info", [] | [_]) => {
            let arity = args.len();
            let message = format!(
                "cannot define {kind} module_info/{arity} as it is automatically defined by Erlang"
            );
            file_error(meta, worded("module_info", message))
        }
        ("is_record", [_, _]) if matches!(kind, "def" | "defp") => {
            let message = format!(
                "cannot define {kind} is_record/2 due to compatibility with the Erlang compiler (it is a known limitation)"
            );
            file_error(meta, worded("is_record", message))
        }
        _ => Ok(()),
    }
}

/// `elixir_def:store_definition/5` and `/10`, for a clause that
/// `def` or `defp` defines (`kernel_macros::function_clause`).
/// The state a clause expands in: a macro's may read `__CALLER__`
/// (`elixir_def:env_for_expansion/3`).
fn clause_state(kind: &str) -> ExState {
    ExState {
        caller: kind.starts_with("defmacro"),
        ..ExState::new()
    }
}

pub(crate) fn store_definition(
    kind: &str,
    call: &Term,
    body: Option<&Term>,
    e: &Env,
    definitions: &mut Definitions,
) -> Expanded<()> {
    let (head, guards) = extract_guards(call);
    let (name, name_meta, args) = match triple(head) {
        Some((Term::Atom(name), name_meta, Term::Atom(_))) => (name.clone(), name_meta, Vec::new()),
        Some((Term::Atom(name), name_meta, args)) if list(args).is_some() => (
            name.clone(),
            name_meta,
            list(args).unwrap_or_default().to_vec(),
        ),
        // At the definition's line alone, `[{line, Line}]`.
        _ => {
            let line = Term::keywords(vec![("line", Term::int(e.line))]);
            let message =
                quoted::to_string(head).map(|head| format!("invalid syntax in {kind} {head}"));
            return file_error(&line, worded("invalid_def", message));
        }
    };
    if get(name_meta, "keep").is_some()
        || get(name_meta, "generated").is_some()
        || get(name_meta, "context").is_some()
    {
        return unsupported("a definition a macro quoted");
    }
    let mut def_meta = vec![Term::tuple(vec![Term::atom("line"), Term::int(e.line)])];
    if let Some(column) = get(name_meta, "column") {
        def_meta.push(Term::tuple(vec![Term::atom("column"), column.clone()]));
    }
    let def_meta = Term::list(def_meta);
    assert_valid_name(kind, &name, &args, &def_meta)?;
    let (args, defaults) = defaults::split(&args);
    let arity = args.len();
    let mut fun_env = e.clone();
    fun_env.function = Some((name.clone(), arity));
    let clauses = match body {
        // `def_to_clauses/6` of a head without a body: Elixir logs each
        // argument that is not a variable, then a guard, and goes on.
        None => {
            let is_var = |arg: &Term| matches!(triple(arg), Some((Term::Atom(_), _, Term::Atom(_))));
            for _ in args.iter().filter(|arg| !is_var(arg)) {
                module_error(&def_meta, e, worded("invalid_function_head", function_head("patterns")))?;
            }
            if !guards.is_empty() {
                module_error(&def_meta, e, worded("invalid_function_head", function_head("guards")))?;
            }
            Vec::new()
        }
        Some(body) => match list(body) {
            Some([Term::Tuple(pair)]) if pair.len() == 2 && atom(&pair[0]) == Some("do") => {
                vec![def(&def_meta, &args, &guards, &pair[1], clause_state(kind), fun_env)?]
            }
            Some(options)
                if options
                    .iter()
                    .any(|option| matches!(option, Term::Tuple(pair) if pair.len() == 2 && atom(&pair[0]) == Some("do"))) =>
            {
                // `def_to_clauses/6`: a body with `rescue`, `catch`, `else`
                // or `after` is a `try` marked as the definition's.
                let meta = meta::prepend(&def_meta, "definition", Term::atom(kind));
                let body = Term::call(Term::atom("try"), meta, Term::list(vec![body.clone()]));
                vec![def(&def_meta, &args, &guards, &body, clause_state(kind), fun_env)?]
            }
            _ => {
                let message = format!("missing :do option in \"{kind}\"");
                return file_error(&def_meta, worded("missing_option", message));
            }
        },
    };
    match definitions.stored.get_mut(&(name.clone(), arity)) {
        Some(_) if !defaults.is_empty() => {
            return unsupported("defaults in a later clause of a definition");
        }
        Some(stored) => {
            if stored.kind != kind {
                let line = get(&stored.meta, "line")
                    .and_then(quoted::to_string)
                    .unwrap_or_default();
                let message = format!(
                    "{kind} {name}/{arity} already defined as {} in {}:{line}",
                    stored.kind, e.file
                );
                return file_error(&def_meta, worded("changed_kind", message));
            }
            let last = definitions.last.as_ref();
            check_valid_clause(&def_meta, e, kind, (&name, arity), stored, last, &clauses);
            stored.clauses.extend(clauses);
        }
        None => {
            let meta = if defaults.is_empty() {
                def_meta.clone()
            } else {
                meta::prepend(&def_meta, "defaults", Term::int(defaults.len() as i64))
            };
            definitions.stored.insert(
                (name.clone(), arity),
                Definition {
                    kind: kind.to_owned(),
                    meta,
                    clauses,
                },
            );
            if !defaults.is_empty() {
                defaults::store(kind, &name, arity, &def_meta, &defaults, e, definitions)?;
            }
        }
    }
    definitions.last = Some((name, arity));
    Ok(())
}

/// `check_valid_clause/9`: a later clause of a stored definition, warned
/// of with the file alone where the definition stored last is another, or
/// is the same and this clause a head without a body.
fn check_valid_clause(
    meta: &Term,
    e: &Env,
    kind: &str,
    (name, arity): (&str, usize),
    stored: &Definition,
    last: Option<&(String, usize)>,
    clauses: &[Term],
) {
    let Some((last_name, last_arity)) = last else {
        return;
    };
    let line = meta::line(&stored.meta);
    let (reason, message) = if last_name == name && *last_arity == arity {
        if !clauses.is_empty() {
            return;
        }
        let message = format!(
            "function head for {kind} {name}/{arity} must come at the top of its direct implementation. Instead of:\n\n    def add(a, b), do: a + b\n    def add(a, b)\n\none should write:\n\n    def add(a, b)\n    def add(a, b), do: a + b\n"
        );
        (Reason::LateFunctionHead, message)
    } else if last_name == name {
        let message = format!(
            "clauses with the same name should be grouped together, \"{kind} {name}/{arity}\" was previously defined ({}:{line})",
            e.file
        );
        (Reason::UngroupedName, message)
    } else {
        let message = format!(
            "clauses with the same name and arity (number of arguments) should be grouped together, \"{kind} {name}/{arity}\" was previously defined ({}:{line})",
            e.file
        );
        (Reason::UngroupedArity, message)
    };
    file_warn_in_file(meta, e, reason, message);
}
