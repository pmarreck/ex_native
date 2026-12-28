// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_compiler.erl (the top level and the defmodule
// fast path) and lib/elixir/src/elixir_module.erl. The debug-info
// checks and their source notices are in definitions/payload.rs.

//! Modules and their definitions: a file whose top level only defines
//! modules, each module's body, its `def` and `defp` forms, which
//! ExNative's own kernel_macros.rs takes apart and functions.rs stores,
//! and the payload of the debug info Elixir writes for the module.

mod body;
mod callbacks;
mod exception;
pub(crate) mod fragments;
mod guards;
pub(crate) mod overridable;
mod payload;
pub(crate) use payload::entries;
mod protocol;
mod specs;
mod top_eval;

use body::compile;
pub(crate) use protocol::Contract;
use protocol::Implementation;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::rc::Rc;

use exnative_syntax::term::Term;

use crate::derived_inspect::DerivedInspect;
use crate::dispatch::{self, Alias};
use crate::expand::expand;
use crate::kernel_macros;
use crate::lexical;
use crate::meta::{self, atom, list, triple};
use crate::require_file;
use crate::state::{Env, ExState, Exports, Loader};
use crate::warnings::Warnings;
use crate::{Diagnostic, Expanded, Stop, directives, unsupported};

/// A module the file defines: its name, as its atom's text, and its
/// `{:elixir_v1, info, specs}` payload, or why the expansion stopped.
#[derive(Debug)]
pub struct ExpandedModule {
    pub name: String,
    pub(crate) protocol: Option<Rc<protocol::Contract>>,
    pub payload: Expanded<Term>,
    /// Its public functions, which a later module may import, when the
    /// expander expanded it.
    pub exports: Option<Exports>,
    /// The built-in defexception constructor survived user overrides.
    pub default_exception: bool,
    /// What `@derive {Inspect, options}` shows of the module's struct, if
    /// that is not every field.
    pub derived_inspect: Option<DerivedInspect>,
}

/// What a file expands to: the modules it defines, or why Elixir rejects
/// it.
#[derive(Debug)]
pub enum Expansion {
    /// The modules the file defines, and the warnings its expansion emits.
    Modules {
        modules: Vec<ExpandedModule>,
        aliases: lexical::AliasSites,
        warnings: Warnings,
    },
    Rejected(Rejection),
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

/// Why Elixir rejects a file: the errors it reports, in order, and the
/// exception it raised to stop, when that is not the `CompileError` its
/// reported errors end with, with the warnings the file emitted before.
#[derive(Debug, Default, PartialEq)]
pub struct Rejection {
    pub errors: Vec<Diagnostic>,
    pub raised: Option<crate::Exception>,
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

/// Preserve the caller's exact path for __ENV__.file. The relative_file
/// metadata shortens absolute paths only inside the compilation directory.
pub fn expand_file_from(
    forms: &Term,
    file: &str,
    cwd: &Path,
    library: crate::library::Library,
) -> Expanded<Expansion> {
    let mut env = Env::new(file);
    env.cwd = Some(std::rc::Rc::from(cwd));
    env.library = library;
    if Path::new(file).is_absolute()
        && let Ok(relative) = Path::new(file).strip_prefix(cwd)
        && let Some(path) = relative.to_str()
    {
        env.relative_file = path.into();
    }
    expand_in(forms, env)
}

/// `expand_file/2` with `loader` reading the files a `Code.require_file/2`
/// at the top level requires (crate::require_file).
pub fn expand_file_with(forms: &Term, file: &str, loader: Loader) -> Expanded<Expansion> {
    let mut top = Env::new(file);
    top.loader = Some(loader);
    expand_in(forms, top)
}

/// `expand_file/2` with extra host callbacks for isolated manifest expansion.
pub fn expand_file_with_host(
    forms: &Term,
    file: &str,
    host: Rc<dyn exnative_eval::Host>,
) -> Expanded<Expansion> {
    let mut top = Env::new(file);
    top.host = Some(crate::state::ExtraHost(host));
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
    let mut compiled = (*top.compiled).clone();
    // The modules of the files required so far: loaded, not the file's.
    let mut required: Vec<(String, Option<Exports>)> = (*top.loaded).clone().into_iter().collect();
    let mut protocols = BTreeMap::new();
    let mut available = top.protocols.clone();
    let mut pending = pending.into_iter();
    while let Some(step) = pending.next() {
        let (declaration, mut e) = match step {
            Pending::Module(declaration, e) => (declaration, e),
            Pending::Protocol(contract, e) => {
                let contract = Rc::new(contract);
                let module = contract.build(e.clone(), &compiled)?;
                Rc::make_mut(&mut available).insert(module.name.clone(), contract.clone());
                if !top.discovering
                    && let Ok(payload) = &module.payload
                {
                    compiled.insert(module.name.clone(), Rc::new(payload.clone()));
                }
                protocols.insert(module.name.clone(), (modules.len(), e));
                modules.push(module);
                continue;
            }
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
        e.protocols = available.clone();
        let start = modules.len();
        if let Some(mut rejection) = compile_module(declaration, e, &mut modules)? {
            rejection.warnings = top.warnings.take();
            return Ok(Expansion::Rejected(rejection));
        }
        // The file's last declaration needs no copy of its own payload
        // unless a protocol dispatcher can still be rebuilt below.
        if pending.as_slice().is_empty()
            && available.is_empty()
            && modules[start..].iter().all(|m| m.protocol.is_none())
        {
            break;
        }
        // A declaration can compile nested modules before its own.
        for (offset, done) in modules[start..].iter().enumerate() {
            if let Ok(payload) = &done.payload {
                compiled.insert(done.name.clone(), Rc::new(payload.clone()));
            }
            if let Some(contract) = &done.protocol {
                Rc::make_mut(&mut available).insert(done.name.clone(), contract.clone());
                protocols.insert(done.name.clone(), (start + offset, top.clone()));
            }
        }
        // Later attributes may evaluate the protocol immediately. Update
        // the loaded payload and emitted code together after a defimpl,
        // including implementations nested inside another module.
        if !top.discovering && !available.is_empty() {
            let changed: BTreeSet<_> = modules[start..]
                .iter()
                .filter_map(|m| m.implements().map(str::to_owned))
                .collect();
            for name in changed {
                let Some(contract) = available.get(&name) else {
                    continue;
                };
                let local = protocols.get(&name);
                let mut env = local.map_or(&top, |(_, e)| e).clone();
                // Refreshing an imported protocol does not declare it in
                // the implementation file. Preserve real redefinition warnings.
                if local.is_none() {
                    Rc::make_mut(&mut env.loaded).remove(&name);
                }
                let linked = contract.build(env, &compiled)?;
                if !top.discovering
                    && let Ok(payload) = &linked.payload
                {
                    compiled.insert(name, Rc::new(payload.clone()));
                }
                if let Some((index, _)) = local {
                    modules[*index] = linked;
                }
            }
        }
    }
    let aliases = std::mem::take(&mut top.tracker.borrow_mut().sites);
    lexical::warn_unused(&top);
    let warnings = top.warnings.take();
    Ok(Expansion::Modules {
        modules,
        warnings,
        aliases,
    })
}

/// What the top level does, in order, once it has expanded.
enum Pending {
    Protocol(protocol::Contract, Env),
    /// A module it defines: its metadata, name, body and the environment
    /// its `defmodule` captured.
    Module(Declaration, Env),
    /// A file `Code.require_file/2` requires: its path and the environment
    /// of the call.
    Require(String, Env),
}

struct Declaration {
    meta: Term,
    module: String,
    body: Term,
    implementation: Option<Implementation>,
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
    let Some((head, meta, args)) = triple(form) else {
        return unsupported("a top-level form that is not a defmodule or a directive");
    };
    if triple(head).is_some_and(|(dot, _, _)| atom(dot) == Some(".")) {
        for (module, body, line) in top_eval::eval_remote(form, s, top)? {
            std::rc::Rc::make_mut(&mut top.context_modules).insert(0, module.clone());
            let mut e = top.clone();
            e.line = line;
            e.counter = Rc::new(Cell::new(0));
            e.errors = Rc::new(RefCell::new(Vec::new()));
            e.imported = Rc::new(RefCell::new(BTreeMap::new()));
            pending.push(Pending::Module(
                Declaration {
                    meta: Term::keywords(vec![("line", Term::int(line))]),
                    module,
                    body,
                    implementation: None,
                },
                e,
            ));
        }
        return Ok(None);
    }
    let Term::Atom(name) = head else {
        return unsupported("a top-level form that is not a defmodule or a directive");
    };
    let args = list(args).unwrap_or_default();
    match name.as_str() {
        "defprotocol" => {
            pending.push(Pending::Protocol(
                protocol::Contract::read(meta, args, top)?,
                top.clone(),
            ));
            Ok(None)
        }
        "__block__" => {
            for form in args {
                if let Some(rejection) = top_level(form, fast, s, top, pending)? {
                    return Ok(Some(rejection));
                }
            }
            Ok(None)
        }
        "=" if args.len() == 2 => {
            top_eval::bind(form, s, top)?;
            Ok(None)
        }
        "for" if !args.is_empty() => {
            top_eval::comprehension(args, s, top, &mut |branch, ls, lt| {
                top_level(branch, false, ls, lt, pending)
            })
        }
        "if" | "unless" => {
            let [cond, opts] = args else {
                return unsupported(format!("a top-level {name}"));
            };
            let Some(then_branch) = meta::get(opts, "do") else {
                return unsupported(format!("a top-level {name} without do"));
            };
            let else_branch = meta::get(opts, "else");
            let mut cond_env = top.clone();
            if cond_env.module.is_none() {
                cond_env.module = Some("Elixir.Kernel".to_owned());
            }
            let (expanded_cond, next_s, _) = expand(cond, s.clone(), cond_env)?;
            *s = next_s;
            let value = crate::attributes::run("Elixir.Kernel", top, &expanded_cond)
                .map_err(|err| Stop::Unsupported(format!("top-level {name} condition: {err:?}")))?;
            let truthy = !matches!(
                value,
                exnative_eval::Value::Atom(ref atom) if atom == "false" || atom == "nil"
            );
            let chosen = if truthy ^ (name == "unless") {
                Some(then_branch)
            } else {
                else_branch
            };
            if let Some(branch) = chosen {
                return top_level(branch, false, s, top, pending);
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
        "defmodule" | "defimpl" => {
            let declarations = if name == "defimpl" {
                protocol::declarations(meta, args, top)?
            } else {
                let [alias, options] = args else {
                    return unsupported("a defmodule without an alias and a do block");
                };
                let body = do_block(options)
                    .ok_or_else(|| Stop::Unsupported("a defmodule without a do block".into()))?;
                let module = module_name(alias, top)?;
                let meta = if fast {
                    meta.clone()
                } else {
                    kernel_macros::defmodule(alias, top)
                };
                vec![Declaration {
                    meta,
                    module,
                    body: body.clone(),
                    implementation: None,
                }]
            };
            // With only modules each compiles in its own top-level
            // environment. Otherwise the newest declaration comes first.
            if fast {
                top.context_modules = Default::default();
            }
            for mut declaration in declarations {
                if !top.body_eval.bindings.borrow().is_empty() {
                    declaration.body = top_eval::substitute_unquotes(&declaration.body, s, top)?;
                }
                // Protocol implementations are created when the body runs.
                // Only defmodule adds a name to the lexical context.
                if declaration.implementation.is_none() {
                    std::rc::Rc::make_mut(&mut top.context_modules)
                        .insert(0, declaration.module.clone());
                }
                let mut e = top.clone();
                e.line = meta::line(meta);
                e.counter = Rc::new(Cell::new(0));
                e.errors = Rc::new(RefCell::new(Vec::new()));
                e.imported = Rc::new(RefCell::new(BTreeMap::new()));
                pending.push(Pending::Module(declaration, e));
            }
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
            _ => {
                if let Some(var) = top_eval::is_top_var(alias)
                    && let Some(module) = top_eval::lookup_atom(var, e)
                {
                    return Ok(module);
                }
                unsupported("a module named by an expression")
            }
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
    declaration: Declaration,
    e: Env,
    modules: &mut Vec<ExpandedModule>,
) -> Expanded<Option<Rejection>> {
    let logged = e.errors.clone();
    let Declaration {
        meta,
        module,
        body,
        implementation,
    } = declaration;
    let payload = compile(&meta, &module, body, implementation.as_ref(), e, modules);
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
        Ok(expanded) => {
            modules.push(expanded);
            Ok(None)
        }
        Err(stop) => {
            modules.push(ExpandedModule {
                name: module,
                payload: Err(stop),
                default_exception: false,
                derived_inspect: None,
                protocol: None,
                exports: None,
            });
            Ok(None)
        }
    }
}

impl ExpandedModule {
    pub fn is_protocol(&self) -> bool {
        self.protocol.is_some()
    }

    pub(crate) fn implements(&self) -> Option<&str> {
        protocol::implemented_protocol(self.payload.as_ref().ok()?)
    }
}
