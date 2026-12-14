// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_compiler.erl (the top level and the defmodule
// fast path), lib/elixir/src/elixir_module.erl,
// lib/elixir/src/elixir_def.erl, lib/elixir/src/elixir_import.erl
// (ensure_no_local_conflict/3) and lib/elixir/src/elixir_erl.erl
// (get_ann/1), and from the Elixir code of
// Kernel.def/2 and Kernel.defp/2 in lib/elixir/lib/kernel.ex.

//! Modules and their definitions: a file whose top level only defines
//! modules, each module's `def` and `defp` clauses, and the payload of the
//! debug info Elixir writes for the module.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use exnative_syntax::term::Term;

use crate::clauses::{def, extract_guards};
use crate::dispatch::{self, Alias};
use crate::lexical;
use crate::meta::{self, atom, get, list, triple};
use crate::quoted;
use crate::reachable::unreachable;
use crate::state::{Env, ExState, Exports};
use crate::warnings::Warnings;
use crate::{
    Diagnostic, Expanded, Stop, directives, file_error, module_error, raise, unsupported, worded,
};

/// A module the file defines: its name, as its atom's text, and its
/// `{:elixir_v1, info, specs}` payload, or why the expansion stopped.
#[derive(Debug)]
pub struct ExpandedModule {
    pub name: String,
    pub payload: Expanded<Term>,
    /// Its public functions, which a later module may import, when the
    /// expander expanded it.
    pub exports: Option<Exports>,
}

/// What a file expands to: the modules it defines, or why Elixir rejects
/// it.
#[derive(Debug)]
pub enum Expansion {
    /// The modules the file defines, and the warnings its expansion emits.
    Modules {
        modules: Vec<ExpandedModule>,
        warnings: Warnings,
    },
    Rejected(Rejection),
}

/// Why Elixir rejects a file: the errors it reports, in order, and the
/// exception it raised to stop, when that is not the `CompileError` its
/// reported errors end with, with the warnings the file emitted before.
#[derive(Debug, Default, PartialEq)]
pub struct Rejection {
    pub errors: Vec<Diagnostic>,
    pub raised: Option<String>,
    pub warnings: Warnings,
}

/// The modules a file defines, from the quoted expressions its source
/// parses to, as `Code.compile_quoted/2` expands them: `defmodule` forms
/// and the lexical directives around them. Any other top-level form is
/// not supported. An error in a top-level directive stops the file before
/// any module compiles; then the first module with an error stops it, as
/// Elixir raises at the end of a module it logged errors in, or at the
/// error that stops it.
pub fn expand_file(forms: &Term, file: &str) -> Expanded<Expansion> {
    // `elixir_compiler:compile/4` expands every top-level form before any
    // module compiles: each directive changes the environment of what
    // follows, and each `defmodule` captures it, with its module among the
    // context's. The modules then compile in order, each with the modules
    // before it loaded. A file of modules alone takes Elixir's fast path
    // (`only_defmodule/1`), which compiles each as it comes, alike.
    let mut top = Env::new(file);
    let mut s = ExState::new();
    let mut pending = Vec::new();
    let fast = only_defmodule(forms);
    if let Some(mut rejection) = top_level(forms, fast, &mut s, &mut top, &mut pending)? {
        rejection.warnings = top.warnings.take();
        return Ok(Expansion::Rejected(rejection));
    }
    let mut modules: Vec<ExpandedModule> = Vec::new();
    for (meta, module, body, mut e) in pending {
        e.loaded = Rc::new(
            modules
                .iter()
                .map(|done| (done.name.clone(), done.exports.clone()))
                .collect(),
        );
        if let Some(mut rejection) = compile_module(&meta, module, &body, e, &mut modules)? {
            rejection.warnings = top.warnings.take();
            return Ok(Expansion::Rejected(rejection));
        }
    }
    lexical::warn_unused(&top);
    let warnings = top.warnings.take();
    Ok(Expansion::Modules { modules, warnings })
}

/// A module the top level defines: its metadata, name, body and the
/// environment its `defmodule` captured.
type Pending = (Term, String, Term, Env);

/// `elixir_compiler:only_defmodule/1`: whether Elixir takes its fast path.
fn only_defmodule(form: &Term) -> bool {
    match triple(form) {
        Some((Term::Atom(name), _, args)) if name == "__block__" => {
            list(args).is_some_and(|forms| forms.iter().all(only_defmodule))
        }
        Some((Term::Atom(name), _, args)) if name == "defmodule" => {
            matches!(list(args), Some([_, options]) if do_block(options).is_some())
        }
        _ => false,
    }
}

/// The top level's forms, expanded in order: directives change `top`, and
/// each `defmodule` joins `pending` with the environment it captures.
/// The fast path compiles a module with the `defmodule`'s metadata;
/// Kernel.defmodule compiles it with its alias's (`module_meta/1`).
fn top_level(
    form: &Term,
    fast: bool,
    s: &mut ExState,
    top: &mut Env,
    pending: &mut Vec<Pending>,
) -> Expanded<Option<Rejection>> {
    let Some((Term::Atom(name), meta, args)) = triple(form) else {
        return unsupported("a top-level form that is not a defmodule or a directive");
    };
    let args = list(args).unwrap_or_default();
    match name.as_str() {
        "__block__" => {
            for form in args {
                if let Some(rejection) = top_level(form, fast, s, top, pending)? {
                    return Ok(Some(rejection));
                }
            }
            Ok(None)
        }
        "alias" | "require" | "import" if !args.is_empty() => {
            match directives::expand_directive(name, meta, args, s.clone(), top.clone()) {
                Ok((_, next_s, next_e)) => {
                    (*s, *top) = (next_s, next_e);
                    Ok(None)
                }
                Err(Stop::Error(fatal)) => Ok(Some(Rejection {
                    errors: vec![fatal],
                    ..Rejection::default()
                })),
                Err(Stop::Raised(exception)) => Ok(Some(Rejection {
                    raised: Some(exception),
                    ..Rejection::default()
                })),
                Err(unsupported) => Err(unsupported),
            }
        }
        "defmodule" => {
            let [alias, options] = args else {
                return unsupported("a defmodule without an alias and a do block");
            };
            let body = do_block(options)
                .ok_or_else(|| Stop::Unsupported("a defmodule without a do block".into()))?;
            let module = module_name(alias, top)?;
            // Off Elixir's fast path, which compiles a module directly,
            // `defmodule` is a macro dispatched through Kernel's import.
            if !fast {
                lexical::kernel_macro("defmodule", 2, top);
            }
            // Kernel.defmodule's `require` with `defined:` adds the module
            // to the context's.
            top.context_modules.push(module.clone());
            let mut e = top.clone();
            e.line = meta::line(meta);
            e.counter = Rc::new(Cell::new(0));
            e.errors = Rc::new(RefCell::new(Vec::new()));
            e.imported = Rc::new(RefCell::new(BTreeMap::new()));
            let module_meta = match triple(alias) {
                _ if fast => meta.clone(),
                Some((_, alias_meta, _)) => alias_meta.clone(),
                None => Term::list(vec![]),
            };
            pending.push((module_meta, module, body.clone(), e));
            Ok(None)
        }
        _ => unsupported(format!("a top-level {name}")),
    }
}

/// The module a `defmodule` names, its alias expanded in `e`.
fn module_name(alias: &Term, e: &Env) -> Expanded<String> {
    match alias {
        Term::Atom(module) => Ok(module.clone()),
        _ => match triple(alias) {
            Some((Term::Atom(aliases), alias_meta, parts)) if aliases == "__aliases__" => {
                match dispatch::expand_or_concat(alias_meta, list(parts).unwrap_or_default(), e)? {
                    Alias::Module(module) => Ok(module),
                    Alias::Concat(..) => {
                        unsupported("a module named by an alias that is not all atoms")
                    }
                }
            }
            _ => unsupported("a module named by an expression"),
        },
    }
}

/// The body of `[do: body]`, exactly one `do` and nothing else.
fn do_block(options: &Term) -> Option<&Term> {
    match list(options)? {
        [Term::Tuple(pair)] if pair.len() == 2 && atom(&pair[0]) == Some("do") => Some(&pair[1]),
        _ => None,
    }
}

/// `elixir_module:compile/6` of one module: its payload joins `modules`,
/// or the errors it logged, with the error or exception that stopped it,
/// reject the file.
fn compile_module(
    meta: &Term,
    module: String,
    body: &Term,
    e: Env,
    modules: &mut Vec<ExpandedModule>,
) -> Expanded<Option<Rejection>> {
    let logged = e.errors.clone();
    let payload = compile(meta, &module, body, e);
    let mut errors = logged.take();
    let rejected = |errors, raised| {
        Ok(Some(Rejection {
            errors,
            raised,
            ..Rejection::default()
        }))
    };
    match payload {
        Err(Stop::Error(fatal)) => {
            errors.push(fatal);
            rejected(errors, None)
        }
        Err(Stop::Raised(exception)) => rejected(errors, Some(exception)),
        // What Elixir would report after an error it logged, the expander
        // cannot tell when it does not handle what comes after.
        Err(Stop::Unsupported(reason)) if !errors.is_empty() => Err(Stop::Unsupported(reason)),
        _ if !errors.is_empty() => rejected(errors, None),
        Ok((payload, exports)) => {
            modules.push(ExpandedModule {
                name: module,
                payload: Ok(payload),
                exports: Some(exports),
            });
            Ok(None)
        }
        Err(stop) => {
            modules.push(ExpandedModule {
                name: module,
                payload: Err(stop),
                exports: None,
            });
            Ok(None)
        }
    }
}

/// A definition as `elixir_def` stores it: its kind, the metadata of its
/// first clause, and its expanded clauses.
struct Definition {
    kind: String,
    meta: Term,
    clauses: Vec<Term>,
}

/// `elixir_module:compile/6` for a module defined at the top level: its
/// body, then the payload of its debug info.
fn compile(meta: &Term, module: &str, body: &Term, mut e: Env) -> Expanded<(Term, Exports)> {
    if module == "nil" || module == "true" || module == "false" || module.contains(['/', '\\']) {
        // `elixir_module:invalid_module_name/1` raises an ArgumentError.
        return raise("Elixir.ArgumentError");
    }
    e.module = Some(module.to_owned());
    let forms = match triple(body) {
        Some((Term::Atom(name), _, args)) if name == "__block__" => {
            list(args).unwrap_or_default().to_vec()
        }
        _ => vec![body.clone()],
    };
    // The body expands before it runs: its directives change the
    // environment of what follows, each of its `def` and `defp` macros
    // advances the module's counter and captures the environment, and only
    // then do the definitions run, their bodies expanding in order.
    e.counter = Rc::new(Cell::new(0));
    let mut s = ExState::new();
    let mut captured = Vec::with_capacity(forms.len());
    for form in &forms {
        match triple(form) {
            Some((Term::Atom(name), form_meta, args))
                if matches!(name.as_str(), "alias" | "require" | "import")
                    && list(args).is_some_and(|args| !args.is_empty()) =>
            {
                let args = list(args).unwrap_or_default();
                let (_, next_s, next_e) =
                    directives::expand_directive(name, form_meta, args, s, e)?;
                (s, e) = (next_s, next_e);
            }
            Some((Term::Atom(name), _, args)) if name == "def" || name == "defp" => {
                lexical::kernel_macro(name, list(args).map_or(0, <[Term]>::len), &e);
                e.counter.set(e.counter.get() + 1);
                captured.push((form, e.clone()));
            }
            _ => return unsupported(format!("a module body form {}", describe(form))),
        }
    }
    let mut definitions = BTreeMap::new();
    for (form, def_env) in captured {
        define(form, &def_env, &mut definitions)?;
    }
    let exports = definitions
        .iter()
        .filter(|(_, definition)| definition.kind == "def" && !definition.clauses.is_empty())
        .map(|(key, _)| key.clone())
        .collect();
    Ok((payload(meta, module, &e, definitions)?, Rc::new(exports)))
}

/// A form of a module body: `def` and `defp` so far, as `Kernel.def/2`
/// expands to `:elixir_def.store_definition/3`, which stores it.
fn define(
    form: &Term,
    e: &Env,
    definitions: &mut BTreeMap<(String, usize), Definition>,
) -> Expanded<()> {
    let Some((Term::Atom(kind), meta, args)) = triple(form) else {
        return unsupported(format!("a module body form {}", describe(form)));
    };
    let (call, body) = match (kind.as_str(), list(args)) {
        ("def" | "defp", Some([call])) => (call, None),
        ("def" | "defp", Some([call, body])) => (call, Some(body)),
        _ => return unsupported(format!("a module body form {}", describe(form))),
    };
    if has_unquotes(call) || body.is_some_and(has_unquotes) {
        return unsupported("unquote in a definition");
    }
    let mut def_env = e.clone();
    def_env.line = meta::line(meta);
    store_definition(kind, call, body, &def_env, definitions)
}

/// What a form is, for an unsupported one.
fn describe(form: &Term) -> String {
    match triple(form) {
        Some((Term::Atom(name), _, args)) => match list(args) {
            Some(args) => format!("{name}/{}", args.len()),
            None => format!("variable {name}"),
        },
        _ => "that is not a call".to_owned(),
    }
}

/// `elixir_quote:has_unquotes/1`, for the forms supported so far.
fn has_unquotes(term: &Term) -> bool {
    match term {
        Term::Tuple(items) => {
            if let [name, _, _] = items.as_slice()
                && matches!(atom(name), Some("unquote" | "unquote_splicing"))
            {
                return true;
            }
            items.iter().any(has_unquotes)
        }
        Term::List { items, tail } => {
            items.iter().any(has_unquotes) || tail.as_deref().is_some_and(has_unquotes)
        }
        _ => false,
    }
}

/// The message of `{invalid_function_head, Prefix}`.
fn function_head(prefix: &str) -> String {
    format!(
        "{prefix} are not allowed in function head, only variables and default arguments (using \\\\)\n\nIf you did not intend to define a function head, make sure your function definition has the proper syntax by wrapping the arguments in parentheses and using the do keyword accordingly:\n\n    def add(a, b), do: a + b\n\n    def add(a, b) do\n      a + b\n    end\n"
    )
}

/// `elixir_def:store_definition/5` and `/10`.
fn store_definition(
    kind: &str,
    call: &Term,
    body: Option<&Term>,
    e: &Env,
    definitions: &mut BTreeMap<(String, usize), Definition>,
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
    if args
        .iter()
        .any(|arg| triple(arg).is_some_and(|(n, _, _)| atom(n) == Some("\\\\")))
    {
        return unsupported("default arguments");
    }
    let mut def_meta = vec![Term::tuple(vec![Term::atom("line"), Term::int(e.line)])];
    if let Some(column) = get(name_meta, "column") {
        def_meta.push(Term::tuple(vec![Term::atom("column"), column.clone()]));
    }
    let def_meta = Term::list(def_meta);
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
                vec![def(&def_meta, &args, &guards, &pair[1], ExState::new(), fun_env)?]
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
                vec![def(&def_meta, &args, &guards, &body, ExState::new(), fun_env)?]
            }
            _ => {
                let message = format!("missing :do option in \"{kind}\"");
                return file_error(&def_meta, worded("missing_option", message));
            }
        },
    };
    match definitions.get_mut(&(name.clone(), arity)) {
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
            stored.clauses.extend(clauses);
        }
        None => {
            definitions.insert(
                (name, arity),
                Definition {
                    kind: kind.to_owned(),
                    meta: def_meta,
                    clauses,
                },
            );
        }
    }
    Ok(())
}

/// The `{:elixir_v1, info, specs}` payload `elixir_module:compile/7` builds
/// and `elixir_erl` writes, for a module without attributes or types.
fn payload(
    meta: &Term,
    module: &str,
    e: &Env,
    definitions: BTreeMap<(String, usize), Definition>,
) -> Expanded<Term> {
    let file = e.file.as_str();
    if file.starts_with('/') {
        return unsupported(
            "an absolute file path, which relative_file makes relative to the working directory",
        );
    }
    // `elixir_def:fetch_definitions/2` sorts the definitions and collects
    // them in reverse. The map orders names by their bytes, as Erlang
    // orders atoms.
    // A head no clause followed Elixir logs as it fetches the definitions,
    // in their order, and leaves out.
    for ((name, arity), definition) in &definitions {
        if definition.clauses.is_empty() {
            let kind = &definition.kind;
            let message =
                format!("implementation not provided for predefined {kind} {name}/{arity}");
            module_error(&definition.meta, e, worded("function_head", message))?;
        }
    }
    // `elixir_import:ensure_no_local_conflict/3`, over the fetched
    // definitions in the reverse order they collect in: an imported
    // function or macro a function called conflicts with a local
    // definition of its name and arity.
    let imported = e.imported.borrow().clone();
    for ((name, arity), definition) in definitions.iter().rev() {
        if !definition.clauses.is_empty()
            && let Some(receiver) = imported.get(&(name.clone(), *arity))
        {
            let message = quoted::to_string(&Term::atom(receiver)).map(|receiver| {
                format!("imported {receiver}.{name}/{arity} conflicts with local function")
            });
            module_error(&definition.meta, e, worded("import_conflict", message))?;
        }
    }
    let mut entries = Vec::with_capacity(definitions.len());
    for ((name, arity), definition) in definitions.iter().rev() {
        if definition.clauses.is_empty() {
            continue;
        }
        entries.push(Term::tuple(vec![
            Term::tuple(vec![Term::atom(name), Term::int(*arity as i64)]),
            Term::atom(&definition.kind),
            definition.meta.clone(),
            Term::list(definition.clauses.clone()),
        ]));
    }
    let unreachable = unreachable(definitions.iter().map(|((name, arity), definition)| {
        (
            name.as_str(),
            *arity,
            definition.kind.as_str(),
            definition.clauses.as_slice(),
        )
    }));
    let unreachable = unreachable
        .into_iter()
        .map(|(name, arity)| Term::tuple(vec![Term::atom(&name), Term::int(arity as i64)]))
        .collect();
    let nil = Term::atom("nil");
    let empty = || Term::list(vec![]);
    let info = Term::Map(vec![
        (Term::atom("after_verify"), empty()),
        (Term::atom("anno"), annotation(meta)?),
        (Term::atom("attributes"), empty()),
        (Term::atom("compile_opts"), empty()),
        (Term::atom("defines_behaviour"), Term::atom("false")),
        (Term::atom("definitions"), Term::list(entries)),
        (Term::atom("deprecated"), empty()),
        (Term::atom("file"), Term::binary(file)),
        (Term::atom("impls"), empty()),
        (Term::atom("module"), Term::atom(module)),
        (Term::atom("relative_file"), Term::binary(file)),
        (Term::atom("struct"), nil),
        (Term::atom("unreachable"), Term::list(unreachable)),
    ]);
    Ok(Term::tuple(vec![Term::atom("elixir_v1"), info, empty()]))
}

/// `elixir_erl:get_ann/1`: the line, or the line and column, the last of
/// each in the metadata.
fn annotation(meta: &Term) -> Expanded<Term> {
    let (mut line, mut column) = (Term::int(0), None);
    for item in list(meta).unwrap_or_default() {
        match item {
            Term::Tuple(pair) if pair.len() == 2 => match (atom(&pair[0]), &pair[1]) {
                (Some("generated"), value) if atom(value) == Some("true") => {
                    return unsupported("a generated module");
                }
                (Some("line"), value @ Term::Integer(_)) => line = value.clone(),
                (Some("column"), value @ Term::Integer(_)) => column = Some(value.clone()),
                _ => {}
            },
            _ => {}
        }
    }
    Ok(match column {
        Some(column) => Term::tuple(vec![line, column]),
        None => line,
    })
}
