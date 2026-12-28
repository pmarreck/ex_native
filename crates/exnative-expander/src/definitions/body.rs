// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from Elixir's lib/elixir/src/elixir_module.erl.

//! Expand the body before running its expressions and storing its definitions.

use exnative_syntax::term::Term;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::fragments::Pending;
use super::payload::payload;
use super::{
    Declaration, ExpandedModule, Implementation, exception, fragments, guards, protocol, specs,
};
use crate::at_macro::{self, At};
use crate::attributes::{self, Attributes};
use crate::dispatch::{self, Import};
use crate::expand::expand;
use crate::functions::Definitions;
use crate::meta::{self, list, triple};
use crate::modules_table::MODULES;
use crate::state::{Env, ExState};
use crate::warnings::{self, Reason};
use crate::{
    Expanded, defstruct, directives, file_error, kernel_macros, kernel_source, macro_expand,
    quoted, raise, unsupported, worded,
};

use super::RESERVED;
use super::top_eval::{nested_module, store_clause as store};

/// `elixir_module:compile/6` for a module defined at the top level: its
/// body, then the payload of its debug info.
pub(super) fn compile(
    meta: &Term,
    module: &str,
    body: Term,
    implementation: Option<&Implementation>,
    mut e: Env,
    modules: &mut Vec<ExpandedModule>,
) -> Expanded<ExpandedModule> {
    if module == "nil" || module == "true" || module == "false" || module.contains(['/', '\\']) {
        // `elixir_module:invalid_module_name/1` raises an ArgumentError.
        return raise("Elixir.ArgumentError");
    }
    if let Some(parent) = &e.module
        && let Some(fields) = e.struct_fields.borrow().as_ref()
    {
        Rc::make_mut(&mut e.enclosing_structs).insert(parent.clone(), fields.clone());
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
    if e.loaded.contains_key(module) || e.library.defined_in_memory(module) {
        let line = Term::keywords(vec![("line", Term::int(meta::line(meta)))]);
        let message = quoted::to_string(&Term::atom(module)).map(|module| {
            format!("redefining module {module} (current version defined in memory)")
        });
        warnings::file_warn_worded(&line, &e, Reason::ModuleDefined, message);
    } else if MODULES.iter().any(|(name, ..)| *name == module)
        && !(module == "Elixir.Kernel" && kernel_source::building())
    {
        use crate::library::HostModules;
        match &e.library.host {
            HostModules::None | HostModules::Bootstrap => (),
            HostModules::Elixir(directory) => {
                let line = Term::keywords(vec![("line", Term::int(meta::line(meta)))]);
                let message = quoted::to_string(&Term::atom(module)).map(|display| {
                format!("redefining module {display} (current version loaded from {directory}/{module}.beam)")
            });
                warnings::file_warn_worded(&line, &e, Reason::ModuleDefined, message);
            }
            HostModules::Unknown => warnings::unsupported(
                &e,
                "a module that redefines one of Elixir's, loaded from a path the expander cannot name",
            ),
        }
    }
    // The body expands before it runs: its directives change the
    // environment of what follows, each of its `def` and `defp` macros
    // advances the module's counter and captures the environment, each
    // `@name value` expands its value, and only then does the body run:
    // the attributes take their values and the definitions are stored, in
    // order, their bodies expanding as they are.
    e.counter = Rc::new(Cell::new(0));
    e.body_eval = Rc::default();
    e.attributes = Rc::new(RefCell::new(Attributes::default()));
    if let Some(implementation) = implementation {
        implementation.validate(&e)?;
        implementation.init(&mut e.attributes.borrow_mut());
    }
    e.struct_fields = Rc::new(RefCell::new(None));
    e.derived_inspect = Rc::new(RefCell::new(None));
    let mut definitions = Definitions::default();
    e.defined = Rc::clone(&definitions.stored);
    e.overrides = Default::default();
    e.used_private = Rc::new(RefCell::new(BTreeSet::new()));
    let mut specs = specs::Specs::default();
    let mut exception = None;
    let mut hooks = std::collections::VecDeque::new();
    let mut in_callback = false;
    let mut form = body;
    loop {
        let (steps, next) = collect(module, form, ExState::new(), e, &mut specs)?;
        e = next;
        let mut queue: std::collections::VecDeque<Step> = steps.into();
        while let Some(mut step) = queue.pop_front() {
            // Keep each declaration's lexical snapshot, but make every child
            // compiled up to this point available to the code that runs now.
            match &mut step {
                Step::Nested(_, env)
                | Step::Protocol(_, env)
                | Step::Define(_, env)
                | Step::Guard(_, env)
                | Step::Generated(_, env)
                | Step::Spec(_, _, env) => {
                    env.loaded = e.loaded.clone();
                    env.compiled = e.compiled.clone();
                }
                Step::Comprehension(_, envs) => {
                    for env in envs {
                        env.loaded = e.loaded.clone();
                        env.compiled = e.compiled.clone();
                    }
                }
                Step::Override(..)
                | Step::Eval(_)
                | Step::Set { .. }
                | Step::Struct { .. }
                | Step::Conditional { .. } => {}
            }
            match step {
                Step::Nested(declaration, captured) => {
                    let start = modules.len();
                    let nested = compile(
                        &declaration.meta,
                        &declaration.module,
                        declaration.body,
                        declaration.implementation.as_ref(),
                        *captured,
                        modules,
                    )?;
                    modules.push(nested);
                    for done in &modules[start..] {
                        Rc::make_mut(&mut e.loaded).insert(done.name.clone(), done.exports.clone());
                        if let Ok(payload) = &done.payload {
                            Rc::make_mut(&mut e.compiled)
                                .insert(done.name.clone(), Rc::new(payload.clone()));
                        }
                    }
                }
                Step::Protocol(contract, captured) => {
                    let contract = Rc::new(contract);
                    let built = contract.build(*captured, &e.compiled)?;
                    Rc::make_mut(&mut e.protocols).insert(built.name.clone(), contract);
                    Rc::make_mut(&mut e.loaded).insert(built.name.clone(), built.exports.clone());
                    if let Ok(payload) = &built.payload {
                        Rc::make_mut(&mut e.compiled)
                            .insert(built.name.clone(), Rc::new(payload.clone()));
                    }
                    modules.push(built);
                }
                Step::Override(at, value) => {
                    let declaration = super::overridable::evaluate(module, &e, &value)?;
                    let keys = declaration.keys(&at, &e, &definitions)?;
                    e.overrides
                        .borrow_mut()
                        .mark(module, &at, keys, &mut definitions)?
                }
                Step::Eval(value) => {
                    if let Err(stop) = attributes::run(module, &e, &value) {
                        return unsupported(format!("a module expression stopped: {stop:?}"));
                    }
                    let generated =
                        std::mem::take(&mut e.body_eval.generated_defs.borrow_mut().forms);
                    for (env_id, form, file) in generated {
                        let mut def_env = e.body_eval.generated_defs.borrow().envs[env_id].clone();
                        def_env.loaded = e.loaded.clone();
                        def_env.compiled = e.compiled.clone();
                        super::top_eval::store_at(&form, &def_env, file, &mut definitions)?;
                    }
                }
                Step::Set { name, value, .. } if name == "before_compile" => {
                    if in_callback {
                        return unsupported("@before_compile inside a before-compile callback");
                    }
                    hooks.push_back(super::callbacks::Callback::register(module, &e, &value)?);
                }
                Step::Set { name, value, line } => {
                    attributes::set(module, &e, &name, &value, line)?;
                }
                Step::Struct {
                    fields,
                    site,
                    counter,
                } => {
                    defstruct::define(module, &fields, site, &e, &mut definitions)?;
                    if let Some(counter) = counter {
                        exception = Some(exception::Exception::new(site, counter, &e));
                    }
                }
                Step::Guard(form, env) => {
                    guards::store(&form, &env, &mut definitions)?;
                    env.attributes.borrow_mut().consume_doc();
                }
                Step::Define(form, def_env) => {
                    store(&form, &def_env, &mut definitions)?;
                }
                Step::Comprehension(value, envs) => {
                    for group in fragments::evaluate(module, &e, &value)? {
                        let Some(forms) = list(&group) else {
                            return unsupported("invalid generated definitions");
                        };
                        if forms.len() != envs.len() {
                            return unsupported("missing generated definitions");
                        }
                        for (form, env) in forms.iter().zip(&envs) {
                            store(form, env, &mut definitions)?;
                        }
                    }
                }
                Step::Generated(value, def_env) => {
                    for form in fragments::evaluate(module, &e, &value)? {
                        store(&form, &def_env, &mut definitions)?;
                    }
                }
                Step::Spec(name, value, spec_env) => {
                    for form in fragments::evaluate(module, &e, &value)? {
                        specs.add(&name, &form, &spec_env)?;
                    }
                }
                Step::Conditional(conditional, saved_s) => {
                    if let Some(branch) = conditional.select(module, &e)? {
                        let (branch_steps, next_e) =
                            collect(module, branch, *saved_s, e, &mut specs)?;
                        e = next_e;
                        for sub in branch_steps.into_iter().rev() {
                            queue.push_front(sub);
                        }
                    }
                }
            }
        }

        // Each hook sees the defaults, and can itself override a function
        // that a previous hook or the module body has already wrapped.
        e.overrides.borrow_mut().restore(module, &mut definitions)?;
        for extra in e.attributes.borrow_mut().take_before_compile() {
            hooks.push_back(super::callbacks::Callback::from_term(&extra)?);
        }
        let Some(hook) = hooks.pop_front() else {
            break;
        };
        in_callback = true;
        form = hook.expand(meta, &e)?;
    }
    if let Some(implementation) = implementation {
        implementation.define(meta, &mut definitions)?;
    }
    let default_exception = exception.is_some()
        && !definitions
            .stored
            .borrow()
            .contains_key(&("exception".into(), 1));
    if let Some(exception) = &exception {
        exception.define(module, &mut definitions)?;
    }
    let stored = definitions.stored.take();
    let exports = stored
        .iter()
        .filter(|(_, definition)| definition.kind == "def" && !definition.clauses.is_empty())
        .map(|(key, _)| key.clone())
        .collect();
    Ok(ExpandedModule {
        name: module.into(),
        protocol: None,
        default_exception,
        payload: Ok(payload(
            meta,
            module,
            &e,
            stored,
            implementation,
            exception.as_ref(),
            specs,
        )?),
        exports: Some(Rc::new(exports)),
        derived_inspect: e.derived_inspect.take(),
    })
}

/// What a module's body does as it runs, in order: an attribute set to its
/// value, expanded, or a definition, with the environment its `def` or
/// `defp` captured.
enum Step {
    Override(Term, Term),
    Eval(Term),
    Set {
        name: String,
        value: Term,
        line: i64,
    },
    Nested(Declaration, Box<Env>),
    Protocol(protocol::Contract, Box<Env>),
    Define(Term, Box<Env>),
    Guard(Term, Box<Env>),
    Generated(Term, Box<Env>),
    Spec(String, Term, Box<Env>),
    Comprehension(Term, Vec<Env>),
    /// Expanded fields and, for defexception, the macro invocation counter.
    Struct {
        counter: Option<Term>,
        fields: Term,
        site: defstruct::Site,
    },
    Conditional(fragments::Conditional, Box<ExState>),
}

fn nested(declaration: Declaration, form_meta: &Term, e: &Env) -> Step {
    let mut captured = e.clone();
    captured.line = meta::line(form_meta);
    captured.imported = Rc::new(RefCell::new(BTreeMap::new()));
    Step::Nested(declaration, Box::new(captured))
}

// @big_o {"function":"exnative_expander::definitions::body::collect","id":"body_pending","n":"expanded forms including macro results","work":"pending form visits excluding expansion and scope copies","model":"O(n)"}
fn collect(
    module: &str,
    body: Term,
    mut s: ExState,
    mut e: Env,
    specs: &mut specs::Specs,
) -> Expanded<(Vec<Step>, Env)> {
    let mut steps = Vec::new();
    // A macro can emit several declarations. Expand them one at a time
    // in the caller's evolving environment. In particular, use emits a
    // require followed by a call whose result can itself be a block.
    let mut pending = vec![Pending::Form(body, 0)];
    while let Some((mut item, depth)) = Pending::next(&mut pending, &mut s) {
        if let Term::Tuple(parts) = &mut item
            && let [Term::Atom(op), _, Term::List { items, tail: None }] = parts.as_mut_slice()
            && op == "__block__"
        {
            pending.extend(items.drain(..).rev().map(|form| Pending::Form(form, depth)));
            continue;
        }
        let form = &item;
        if let Some((head, form_meta, args)) = triple(form)
            && macro_expand::is_body_macro(head, form_meta, args, &e)
            && let Some(result) = macro_expand::once(form, &e)?
        {
            if depth >= 256 {
                return unsupported("more than 256 successive module macro expansions");
            }
            pending.push(Pending::Form(result, depth + 1));
            continue;
        }
        let unwrapped = macro_expand::unwrap_kernel_def(form, &e);
        let qualified = unwrapped.is_some();
        if let Some(unwrapped) = unwrapped {
            item = unwrapped;
        }
        let form = &item;
        if let Some((template, def_env)) = fragments::each(form, &e)? {
            let (value, next_s, next_e) = expand(&template, s, e)?;
            (s, e) = (next_s, next_e);
            steps.push(Step::Generated(value, def_env));
            continue;
        }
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
            Some((Term::Atom(name), _, args))
                if matches!(name.as_str(), "defguard" | "defguardp") =>
            {
                let captured = kernel_macros::capture_definition(name, args, &e);
                // The guard declaration also marks the macro's documentation.
                e.counter.set(e.counter.get() + 1);
                steps.push(Step::Guard(item, Box::new(captured)));
            }
            Some((Term::Atom(name), at, args)) if name == "defoverridable" => {
                let input = super::overridable::input(at, args, &e)?;
                let (value, next_s, next_e) = expand(input, s, e)?;
                (s, e) = (next_s, next_e);
                steps.push(Step::Override(at.clone(), value));
            }
            Some((Term::Atom(name), form_meta, args)) if name == "defprotocol" => {
                let (contract, short) = protocol::Contract::read_nested(
                    module,
                    form_meta,
                    list(args).unwrap_or_default(),
                    &e,
                )?;
                e.counter.set(e.counter.get() + 1);
                if let Some(part) = short {
                    let key = format!("Elixir.{part}");
                    e.aliases.retain(|(n, _)| *n != key);
                    e.aliases.push((key, contract.name.clone()));
                }
                let mut captured = e.clone();
                captured.line = meta::line(form_meta);
                steps.push(Step::Protocol(contract, Box::new(captured)));
            }
            Some((Term::Atom(name), form_meta, args)) if name == "defimpl" => {
                let declarations =
                    protocol::declarations(form_meta, list(args).unwrap_or_default(), &e)?;
                e.counter.set(e.counter.get() + 1);
                for declaration in declarations {
                    steps.push(nested(declaration, form_meta, &e));
                }
            }
            Some((Term::Atom(name), form_meta, args)) if name == "defmodule" => {
                let decl = nested_module(module, args, &mut e)?;
                steps.push(nested(decl, form_meta, &e));
            }
            Some((Term::Atom(name), _, args)) if kernel_macros::defines_function(name) => {
                let def_env = Box::new(kernel_macros::capture_at(name, args, &e, qualified));
                if def_env.definition_has_unquote {
                    let template = Term::list(vec![fragments::template(form)?]);
                    let (value, next_s, next_e) = expand(&template, s, e)?;
                    (s, e) = (next_s, next_e);
                    steps.push(Step::Generated(value, def_env));
                } else {
                    steps.push(Step::Define(item, def_env));
                }
            }
            Some((Term::Atom(name), _, _)) if name == "for" => {
                if let Some((template, def_env)) = fragments::comprehension(form, &e)? {
                    let (value, next_s, next_e) = expand(&template, s, e)?;
                    (s, e) = (next_s, next_e);
                    steps.push(Step::Comprehension(value, def_env));
                } else {
                    let (value, next_s, next_e) = expand(form, s, e)?;
                    (s, e) = (next_s, next_e);
                    steps.push(Step::Eval(value));
                }
            }
            Some((Term::Atom(name), _, args)) if matches!(name.as_str(), "if" | "unless") => {
                if let Some(mut conditional) = fragments::Conditional::parse(name, args) {
                    let (condition, next_s, next_e) = expand(&conditional.condition, s, e)?;
                    (s, e) = (next_s, next_e);
                    conditional.condition = condition;
                    steps.push(Step::Conditional(conditional, Box::new(s.clone())));
                } else {
                    let (value, next_s, next_e) = expand(form, s, e)?;
                    (s, e) = (next_s, next_e);
                    steps.push(Step::Eval(value));
                }
            }
            Some((Term::Atom(name), form_meta, args)) if name == "@" => {
                let args = list(args).unwrap_or_default();
                if !matches!(
                    dispatch::declaration(form_meta, name, args.len(), &e)?,
                    Import::Macro { .. }
                ) {
                    return unsupported("@ that is not Kernel's macro");
                }
                let (name, value) = match at_macro::at(args, &e)? {
                    At::Spec { name, value } => {
                        e.counter.set(e.counter.get() + 1);
                        if kernel_macros::has_fragment(value) {
                            let template = Term::list(vec![fragments::template(value)?]);
                            let (expanded, next_s, next_e) = expand(&template, s, e)?;
                            (s, e) = (next_s, next_e);
                            steps.push(Step::Spec(name.to_owned(), expanded, Box::new(e.clone())));
                        } else {
                            specs.add(name, value, &e)?;
                        }
                        continue;
                    }
                    At::Read { .. } => {
                        let (value, next_s, next_e) = expand(form, s, e)?;
                        (s, e) = (next_s, next_e);
                        steps.push(Step::Eval(value));
                        continue;
                    }
                    At::Set { name, value } => (name, value),
                };
                e.counter.set(e.counter.get() + 1);
                let (value, next_s, next_e) = expand(value, s, e)?;
                (s, e) = (next_s, next_e);
                steps.push(Step::Set {
                    name: name.to_owned(),
                    value,
                    line: meta::line(form_meta),
                });
            }
            Some((Term::Atom(name), form_meta, args))
                if matches!(name.as_str(), "defstruct" | "defexception")
                    && list(args).is_some_and(|args| args.len() == 1) =>
            {
                // Kernel's macro, recorded and counted as `def`'s is; its
                // fields expand now and run with the body.
                kernel_macros::capture_definition(name, args, &e);
                let fields = &list(args).unwrap_or_default()[0];
                let (fields, counter) = if name == "defexception" {
                    let counter = Term::tuple(vec![Term::atom(module), Term::int(e.counter.get())]);
                    // The nested struct, callback definitions and attributes together
                    // advance the module counter thirteen more times in pinned Elixir.
                    e.counter.set(e.counter.get() + 13);
                    (exception::fields(fields)?, Some(counter))
                } else {
                    // Both generated __struct__ definitions capture this environment.
                    e.counter.set(e.counter.get() + 2);
                    (fields.clone(), None)
                };
                let (fields, next_s, next_e) = expand(&fields, s, e)?;
                (s, e) = (next_s, next_e);
                steps.push(Step::Struct {
                    counter,
                    fields,
                    site: defstruct::Site {
                        line: meta::line(form_meta),
                        generated: meta::is_true(form_meta, "generated"),
                    },
                });
            }
            _ => {
                let (value, next_s, next_e) = expand(form, s, e)?;
                (s, e) = (next_s, next_e);
                steps.push(Step::Eval(value));
            }
        }
    }

    Ok((steps, e))
}
