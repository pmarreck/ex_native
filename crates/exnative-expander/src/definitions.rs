// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_compiler.erl (the top level and the defmodule
// fast path), lib/elixir/src/elixir_module.erl,
// lib/elixir/src/elixir_def.erl, lib/elixir/src/elixir_import.erl
// (ensure_no_local_conflict/3) and lib/elixir/src/elixir_erl.erl
// (get_ann/1).

//! Modules and their definitions: a file whose top level only defines
//! modules, each module's body, its `def` and `defp` forms, which
//! ExNative's own kernel_macros.rs takes apart and functions.rs stores,
//! and the payload of the debug info Elixir writes for the module.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use exnative_syntax::term::Term;

use crate::at_macro::{self, At};
use crate::attributes::{self, Attributes};
use crate::defstruct;
use crate::dispatch::{self, Alias, Import};
use crate::expand::expand;
use crate::functions::{self, Definition, Definitions, describe};
use crate::kernel_macros;
use crate::kernel_source;
use crate::lexical;
use crate::meta::{self, atom, list, triple};
use crate::modules_table::MODULES;
use crate::quoted;
use crate::reachable::unreachable;
use crate::require_file;
use crate::state::{Env, ExState, Exports, Loader};
use crate::undefined;
use crate::warnings::{self, Reason, Warnings};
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
/// parses to, as `Code.compile_quoted/2` expands them: `defmodule` forms,
/// the lexical directives around them and the files `Code.require_file/2`
/// requires (`expand_file_with/3`). Any other top-level form is not
/// supported. An error in a top-level directive stops the file before
/// any module compiles; then the first module with an error stops it, as
/// Elixir raises at the end of a module it logged errors in, or at the
/// error that stops it.
pub fn expand_file(forms: &Term, file: &str) -> Expanded<Expansion> {
    expand_in(forms, Env::new(file))
}

/// `expand_file/2` with `loader` reading the files a `Code.require_file/2`
/// at the top level requires (crate::require_file).
pub fn expand_file_with(forms: &Term, file: &str, loader: Loader) -> Expanded<Expansion> {
    let mut top = Env::new(file);
    top.loader = Some(loader);
    expand_in(forms, top)
}

/// `expand_file/2` with the environment `top` the file starts in.
pub(crate) fn expand_in(forms: &Term, mut top: Env) -> Expanded<Expansion> {
    // `elixir_compiler:compile/4` expands every top-level form before any
    // module compiles: each directive changes the environment of what
    // follows, and each `defmodule` captures it, with its module among the
    // context's. The modules then compile in order, each with the modules
    // before it loaded. A file of modules alone takes Elixir's fast path
    // (`only_defmodule/1`), which compiles each as it comes, alike.
    let mut s = ExState::new();
    let mut pending = Vec::new();
    let fast = only_defmodule(forms);
    if let Some(mut rejection) = top_level(forms, fast, &mut s, &mut top, &mut pending)? {
        rejection.warnings = top.warnings.take();
        return Ok(Expansion::Rejected(rejection));
    }
    let mut modules: Vec<ExpandedModule> = Vec::new();
    let mut compiled: BTreeMap<String, Rc<Term>> = BTreeMap::new();
    // The modules of the files required so far: loaded, not the file's.
    let mut required: Vec<(String, Option<Exports>)> = Vec::new();
    for step in pending {
        let (meta, module, body, mut e) = match step {
            Pending::Module(meta, module, body, e) => (meta, module, body, e),
            Pending::Require(path, e) => {
                for done in require_file::require(&path, &e)? {
                    if let Ok(payload) = &done.payload {
                        compiled.insert(done.name.clone(), Rc::new(payload.clone()));
                    }
                    required.push((done.name, done.exports));
                }
                continue;
            }
        };
        e.loaded = Rc::new(
            required
                .iter()
                .cloned()
                .chain(
                    modules
                        .iter()
                        .map(|done| (done.name.clone(), done.exports.clone())),
                )
                .collect(),
        );
        e.compiled = Rc::new(compiled.clone());
        if let Some(mut rejection) = compile_module(&meta, module, &body, e, &mut modules)? {
            rejection.warnings = top.warnings.take();
            return Ok(Expansion::Rejected(rejection));
        }
        if let Some(ExpandedModule {
            name,
            payload: Ok(payload),
            ..
        }) = modules.last()
        {
            compiled.insert(name.clone(), Rc::new(payload.clone()));
        }
    }
    lexical::warn_unused(&top);
    let warnings = top.warnings.take();
    Ok(Expansion::Modules { modules, warnings })
}

/// What the top level does, in order, once it has expanded.
enum Pending {
    /// A module it defines: its metadata, name, body and the environment
    /// its `defmodule` captured.
    Module(Term, String, Term, Env),
    /// A file `Code.require_file/2` requires: its path and the environment
    /// of the call.
    Require(String, Env),
}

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
/// The fast path compiles a module with the `defmodule`'s metadata; off
/// it, `defmodule` is Kernel's macro (`kernel_macros::defmodule`).
fn top_level(
    form: &Term,
    fast: bool,
    s: &mut ExState,
    top: &mut Env,
    pending: &mut Vec<Pending>,
) -> Expanded<Option<Rejection>> {
    if require_file::is_require(form) {
        return match expand(form, s.clone(), top.clone()) {
            Ok((expanded, next_s, next_e)) => {
                let path = require_file::required_path(&expanded)?;
                (*s, *top) = (next_s, next_e);
                pending.push(Pending::Require(path, top.clone()));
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
        };
    }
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
            // Elixir's fast path compiles the module directly, with the
            // `defmodule`'s metadata; off it, `defmodule` is Kernel's macro.
            let module_meta = if fast {
                meta.clone()
            } else {
                kernel_macros::defmodule(alias, top)
            };
            // On either path the module joins the modules the file defined
            // so far, the environment's `context_modules`.
            top.context_modules.push(module.clone());
            let mut e = top.clone();
            e.line = meta::line(meta);
            e.counter = Rc::new(Cell::new(0));
            e.errors = Rc::new(RefCell::new(Vec::new()));
            e.imported = Rc::new(RefCell::new(BTreeMap::new()));
            pending.push(Pending::Module(module_meta, module, body.clone(), e));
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
                exports,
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

/// The modules `check_module_availability/3` reserves: those named like
/// the types of Elixir's protocols and `Elixir` itself.
const RESERVED: &[&str] = &[
    "Elixir.True",
    "Elixir.False",
    "Elixir.Nil",
    "Elixir.Any",
    "Elixir.BitString",
    "Elixir.PID",
    "Elixir.Reference",
    "Elixir.Elixir",
    "Elixir",
];

/// `elixir_module:compile/6` for a module defined at the top level: its
/// body, then the payload of its debug info.
fn compile(
    meta: &Term,
    module: &str,
    body: &Term,
    mut e: Env,
) -> Expanded<(Term, Option<Exports>)> {
    if module == "nil" || module == "true" || module == "false" || module.contains(['/', '\\']) {
        // `elixir_module:invalid_module_name/1` raises an ArgumentError.
        return raise("Elixir.ArgumentError");
    }
    e.module = Some(module.to_owned());
    // `check_module_availability/3`, at the line of the module's metadata
    // alone: a module Elixir reserves stops the file.
    if RESERVED.contains(&module) {
        let line = Term::keywords(vec![("line", Term::int(meta::line(meta)))]);
        let message = quoted::to_string(&Term::atom(module))
            .map(|module| format!("module {module} is reserved and cannot be defined"));
        return file_error(&line, worded("module_reserved", message));
    }
    // A module the file defined before is loaded, defined in memory. One
    // of Elixir's is loaded from its file, whose path the expander cannot
    // name.
    if e.loaded.contains_key(module) {
        let line = Term::keywords(vec![("line", Term::int(meta::line(meta)))]);
        let message = quoted::to_string(&Term::atom(module)).map(|module| {
            format!("redefining module {module} (current version defined in memory)")
        });
        warnings::file_warn_worded(&line, &e, Reason::ModuleDefined, message);
    } else if MODULES.iter().any(|(name, ..)| *name == module)
        && !(module == "Elixir.Kernel" && kernel_source::building())
    {
        warnings::unsupported(
            &e,
            "a module that redefines one of Elixir's, loaded from a path the expander cannot name",
        );
    }
    let forms = match triple(body) {
        Some((Term::Atom(name), _, args)) if name == "__block__" => {
            list(args).unwrap_or_default().to_vec()
        }
        _ => vec![body.clone()],
    };
    // The body expands before it runs: its directives change the
    // environment of what follows, each of its `def` and `defp` macros
    // advances the module's counter and captures the environment, each
    // `@name value` expands its value, and only then does the body run:
    // the attributes take their values and the definitions are stored, in
    // order, their bodies expanding as they are.
    e.counter = Rc::new(Cell::new(0));
    e.attributes = Rc::new(RefCell::new(Attributes::default()));
    e.struct_fields = Rc::new(RefCell::new(None));
    e.defined = Rc::new(RefCell::new(Vec::new()));
    e.used_private = Rc::new(RefCell::new(BTreeSet::new()));
    let mut s = ExState::new();
    let mut steps = Vec::with_capacity(forms.len());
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
            Some((Term::Atom(name), _, args)) if kernel_macros::defines_function(name) => {
                steps.push(Step::Define(
                    form,
                    Box::new(kernel_macros::capture_definition(name, args, &e)),
                ));
            }
            Some((Term::Atom(name), form_meta, args)) if name == "@" => {
                let args = list(args).unwrap_or_default();
                if !matches!(
                    dispatch::dispatch_import(form_meta, name, args.len(), &e)?,
                    Import::Macro { .. }
                ) {
                    return unsupported("@ that is not Kernel's macro");
                }
                let At::Set { name, value } = at_macro::at(args, &e)? else {
                    return unsupported("an attribute read alone in a module's body");
                };
                if attributes::names_alias(value) {
                    return unsupported(
                        "an attribute whose value names an alias, which Elixir traces at each read",
                    );
                }
                e.counter.set(e.counter.get() + 1);
                let (value, next_s, next_e) = expand(value, s, e)?;
                (s, e) = (next_s, next_e);
                steps.push(Step::Set {
                    name,
                    value,
                    line: meta::line(form_meta),
                });
            }
            Some((Term::Atom(name), form_meta, args))
                if name == "defstruct" && list(args).is_some_and(|args| args.len() == 1) =>
            {
                // Kernel's macro, recorded and counted as `def`'s is; its
                // fields expand now and run with the body.
                kernel_macros::capture_definition(name, args, &e);
                let fields = list(args).unwrap_or_default()[0].clone();
                let (fields, next_s, next_e) = expand(&fields, s, e)?;
                (s, e) = (next_s, next_e);
                steps.push(Step::Struct {
                    fields,
                    line: meta::line(form_meta),
                });
            }
            _ => return unsupported(format!("a module body form {}", describe(form))),
        }
    }
    let mut definitions = Definitions::default();
    for step in steps {
        match step {
            Step::Set { name, value, line } => {
                attributes::set(module, &e.attributes, name, &value, line)?;
            }
            Step::Struct { fields, line } => {
                defstruct::define(module, &fields, line, &e, &mut definitions)?;
                *e.defined.borrow_mut() = entries(&definitions.stored);
            }
            Step::Define(form, def_env) => {
                let clause = kernel_macros::function_clause(form, &def_env)?;
                let (kind, head, body) = (clause.kind, clause.head, clause.body);
                functions::store_definition(kind, &head, body, &clause.env, &mut definitions)?;
                *e.defined.borrow_mut() = entries(&definitions.stored);
            }
        }
    }
    let exports = definitions
        .stored
        .iter()
        .filter(|(_, definition)| definition.kind == "def" && !definition.clauses.is_empty())
        .map(|(key, _)| key.clone())
        .collect();
    Ok((
        payload(meta, module, &e, definitions.stored)?,
        Some(Rc::new(exports)),
    ))
}

/// What a module's body does as it runs, in order: an attribute set to its
/// value, expanded, or a definition, with the environment its `def` or
/// `defp` captured.
enum Step<'a> {
    Set {
        name: &'a str,
        value: Term,
        line: i64,
    },
    Define(&'a Term, Box<Env>),
    /// `defstruct fields`, its fields expanded.
    Struct {
        fields: Term,
        line: i64,
    },
}

/// The `{:elixir_v1, info, specs}` payload `elixir_module:compile/7` builds
/// and `elixir_erl` writes, for a module without types or the attributes
/// Elixir persists, and whose `@compile` gives its compile options.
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
    let entries = entries(&definitions);
    // `compile_error_if_tainted/2`: a module that logged an error fails
    // here, before the type checker runs; `compile_module` rejects it for
    // its errors, so no payload is built.
    if !e.errors.borrow().is_empty() {
        return Ok(Term::atom("nil"));
    }
    // `Module.Types.infer/7` logs each local call no definition answers,
    // and warns of each private definition no public one reaches.
    let checked = definitions.iter().map(|((name, arity), definition)| {
        (
            name.as_str(),
            *arity,
            definition.kind.as_str(),
            &definition.meta,
            definition.clauses.as_slice(),
        )
    });
    undefined::check(module, checked, &e.used_private.borrow(), e)?;
    let unreachable = unreachable(definitions.iter().map(|((name, arity), definition)| {
        (
            name.as_str(),
            *arity,
            definition.kind.as_str(),
            definition.clauses.as_slice(),
        )
    }));
    let defined = |name: &str, arity: usize| {
        definitions
            .get(&(name.to_owned(), arity))
            .is_some_and(|definition| !definition.clauses.is_empty())
    };
    let compile_opts = e.attributes.borrow().compile_opts(defined, &unreachable)?;
    // `warn_unused_attributes/4`, once the module is compiled.
    e.attributes.borrow().warn_unused(e);
    let unreachable = unreachable
        .into_iter()
        .map(|(name, arity)| Term::tuple(vec![Term::atom(&name), Term::int(arity as i64)]))
        .collect();
    let empty = || Term::list(vec![]);
    let info = Term::Map(vec![
        (Term::atom("after_verify"), empty()),
        (Term::atom("anno"), annotation(meta)?),
        (Term::atom("attributes"), empty()),
        (Term::atom("compile_opts"), compile_opts),
        (Term::atom("defines_behaviour"), Term::atom("false")),
        (Term::atom("definitions"), Term::list(entries)),
        (Term::atom("deprecated"), empty()),
        (Term::atom("file"), Term::binary(file)),
        (Term::atom("impls"), empty()),
        (Term::atom("module"), Term::atom(module)),
        (Term::atom("relative_file"), Term::binary(file)),
        (Term::atom("struct"), defstruct::info(e)),
        (Term::atom("unreachable"), Term::list(unreachable)),
    ]);
    Ok(Term::tuple(vec![Term::atom("elixir_v1"), info, empty()]))
}

/// The payload's entries of the definitions that have clauses,
/// `{{name, arity}, kind, meta, clauses}`, in the reverse order
/// `elixir_def:fetch_definitions/2` collects them in.
fn entries(definitions: &BTreeMap<(String, usize), Definition>) -> Vec<Term> {
    definitions
        .iter()
        .rev()
        .filter(|(_, definition)| !definition.clauses.is_empty())
        .map(|((name, arity), definition)| {
            Term::tuple(vec![
                Term::tuple(vec![Term::atom(name), Term::int(*arity as i64)]),
                Term::atom(&definition.kind),
                definition.meta.clone(),
                Term::list(definition.clauses.clone()),
            ])
        })
        .collect()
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
