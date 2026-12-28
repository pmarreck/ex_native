// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_dispatch.erl (expand_import/7's local macros,
// expand_require/7, expand_macro_fun/7, expand_quoted/7 and
// stop_generated/1), lib/elixir/src/elixir_def.erl (local_for/5 and
// track_defmacrop/2), lib/elixir/src/elixir_quote.erl
// (linify_with_context_counter/3) and lib/elixir/src/elixir_utils.erl
// (generated/1).

//! Macros the file defines, run where a call reaches them: the module's
//! own, stored before the call, from a function other than the macro, and
//! a required module's the file defined before. ExNative's evaluator runs
//! the macro's clauses on the call's arguments as the caller wrote them;
//! its result takes the call's line and the caller module's next counter,
//! which keeps the variables the macro introduced apart from the caller's,
//! and expands in the caller's place. A macro the evaluator cannot run, or
//! one that raises, stops the expander.

use std::rc::Rc;

mod builtins;
mod failures;
use exnative_eval::{Program, Value};
use exnative_syntax::term::{Integer, Term};
use failures::why;

use crate::expand::{Out, expand};
use crate::kernel_source::{self, KERNEL};
use crate::meta::{self, atom, list, triple};
use crate::state::{Context, Env, ExState};
use crate::{Expanded, unsupported};

/// Built-in macros run through the same expansion and evaluation as
/// user macros. Project definitions always take precedence.
pub(crate) fn external_payload(receiver: &str, e: &Env) -> Option<Rc<Term>> {
    if let Some(payload) = e.compiled.get(receiver) {
        return Some(payload.clone());
    }
    if e.loaded.contains_key(receiver) || e.module.as_deref() == Some(receiver) {
        return None;
    }
    builtins::provider(receiver)
}

/// The kind of the definition `name/arity` among a payload's or a
/// module's definition entries, `{{name, arity}, kind, meta, clauses}`.
fn kind_of<'a>(entries: &'a [Term], name: &str, arity: usize) -> Option<&'a str> {
    entries.iter().find_map(|entry| match entry {
        Term::Tuple(parts) if parts.len() == 4 => match (&parts[0], &parts[1]) {
            (Term::Tuple(key), Term::Atom(kind))
                if key.len() == 2
                    && atom(&key[0]) == Some(name)
                    && key[1] == Term::int(arity as i64) =>
            {
                Some(kind.as_str())
            }
            _ => None,
        },
        _ => None,
    })
}

/// The definition entries of a payload, `{:elixir_v1, info, specs}`.
fn entries(payload: &Term) -> &[Term] {
    let Term::Tuple(parts) = payload else {
        return &[];
    };
    let Some(Term::Map(info)) = parts.get(1) else {
        return &[];
    };
    info.iter()
        .find_map(|(key, value)| match key {
            Term::Atom(name) if name == "definitions" => list(value),
            _ => None,
        })
        .unwrap_or_default()
}

/// A payload holding `entries` as its definitions alone, which is all the
/// evaluator loads.
pub(crate) fn payload_of(entries: Vec<Term>) -> Term {
    Term::tuple(vec![
        Term::atom("elixir_v1"),
        Term::Map(vec![(Term::atom("definitions"), Term::list(entries))]),
        Term::list(vec![]),
    ])
}

/// Whether the module `payload` holds defines the public macro
/// `name/arity`.
pub(crate) fn defines_macro(payload: &Term, name: &str, arity: usize) -> bool {
    kind_of(entries(payload), name, arity) == Some("defmacro")
}

/// The public macros of the module `payload` holds, each `name/arity`,
/// which an `import` of the module brings in beside its functions.
pub(crate) fn public_macros(payload: &Term) -> Vec<(String, usize)> {
    entries(payload)
        .iter()
        .filter_map(|entry| match entry {
            Term::Tuple(parts) if parts.len() == 4 && atom(&parts[1]) == Some("defmacro") => {
                match &parts[0] {
                    Term::Tuple(key) if key.len() == 2 => match (&key[0], &key[1]) {
                        (Term::Atom(name), Term::Integer(Integer::Small(arity))) => {
                            Some((name.clone(), usize::try_from(*arity).ok()?))
                        }
                        _ => None,
                    },
                    _ => None,
                }
            }
            _ => None,
        })
        .collect()
}

/// `expand_require/7` for a module the file defined before: its payload
/// when the call's receiver is required and has the macro `name/arity`.
/// The dispatch is a compile-time reference to the module.
pub(crate) fn required_macro(
    call_meta: &Term,
    receiver: &str,
    name: &str,
    arity: usize,
    e: &Env,
) -> Option<Rc<Term>> {
    // ExNative's Kernel, always required.
    if receiver == KERNEL {
        let kernel = kernel_source::with_macro(name, arity)?;
        e.tracker
            .borrow_mut()
            .remote_dispatch(receiver, crate::lexical::Mode::Compile);
        return Some(kernel.payload.clone());
    }
    let payload = external_payload(receiver, e)?;
    let required = meta::is_true(call_meta, "required")
        || e.requires
            .binary_search_by(|module| module.as_str().cmp(receiver))
            .is_ok();
    if !required || !defines_macro(&payload, name, arity) {
        return None;
    }
    // `{remote_macro, ...}`.
    e.tracker
        .borrow_mut()
        .remote_dispatch(receiver, crate::lexical::Mode::Compile);
    Some(payload)
}

/// `local_for/5` for a macro: whether the module stored the macro
/// `name/arity` before the call, which a function other than it reaches.
pub(crate) fn is_local_macro(name: &str, arity: usize, e: &Env) -> bool {
    let reaches = e
        .function
        .as_ref()
        .is_some_and(|(function, function_arity)| function != name || *function_arity != arity);
    reaches
        && matches!(
            e.defined
                .borrow()
                .get(&(name.to_owned(), arity))
                .filter(|def| !def.clauses.is_empty())
                .map(|def| def.kind.as_str()),
            Some("defmacro" | "defmacrop")
        )
}

/// A call to the module's own macro `name/arity`, as an imported one's
/// (`dispatch_import/6`), and a private macro counted used
/// (`track_defmacrop/2`).
pub(crate) fn expand_local(
    call_meta: &Term,
    name: &str,
    args: &[Term],
    s: ExState,
    e: Env,
) -> Expanded<Out> {
    let quoted = local_quoted(call_meta, name, args, &e, Some(&s))?;
    expand(&quoted, s, e)
}

pub(crate) fn local_quoted(
    call_meta: &Term,
    name: &str,
    args: &[Term],
    e: &Env,
    state: Option<&ExState>,
) -> Expanded<Term> {
    let Some(module) = e.module.clone() else {
        return unsupported("a local macro outside a module");
    };
    let entries = crate::definitions::entries(&e.defined.borrow());
    if kind_of(&entries, name, args.len()) == Some("defmacrop") {
        e.used_private
            .borrow_mut()
            .insert((name.to_owned(), args.len()));
    }
    run_quoted(
        call_meta,
        &module,
        &payload_of(entries),
        name,
        args,
        true,
        e,
        state,
    )
}

/// `expand_macro_fun/7` and `expand_quoted/7`: the macro `name` of
/// `receiver`, whose definitions `payload` holds, run on a call's
/// arguments, those of a local or imported call marked to stop the call's
/// `generated` (`stop_generated/1`), with the modules the file defined
/// before loaded beside it, for the functions it calls.
#[allow(clippy::too_many_arguments)]
pub(crate) fn expand_macro(
    call_meta: &Term,
    receiver: &str,
    payload: &Term,
    name: &str,
    args: &[Term],
    imported: bool,
    s: ExState,
    e: Env,
) -> Expanded<Out> {
    let quoted = run_quoted(
        call_meta,
        receiver,
        payload,
        name,
        args,
        imported,
        &e,
        Some(&s),
    )?;
    expand(&quoted, s, e)
}

/// Stop before expanding the result's children. Macro.expand/2 only
/// expands the root of this quoted expression again.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_quoted(
    call_meta: &Term,
    receiver: &str,
    payload: &Term,
    name: &str,
    args: &[Term],
    imported: bool,
    e: &Env,
    state: Option<&ExState>,
) -> Expanded<Term> {
    let args: Vec<Term> = if imported {
        args.iter().map(stop_generated).collect()
    } else {
        args.to_vec()
    };
    // ExNative's Kernel runs in the program that loaded it, once; while
    // its source expands, its macros run as any module's own.
    let kernel;
    let loaded;
    let program = if receiver == KERNEL && !kernel_source::building() {
        let Some(built) = kernel_source::kernel() else {
            return unsupported("a macro of ExNative's Kernel, whose source does not expand");
        };
        kernel = built;
        &kernel.program
    } else {
        loaded = load(receiver, payload, e)?;
        &loaded
    };
    let values = args
        .iter()
        .map(|arg| Value::from_term(arg).ok_or(()))
        .collect::<Result<Vec<_>, ()>>();
    let Ok(values) = values else {
        return unsupported("a macro's argument the evaluator cannot hold");
    };
    let logger = receiver == "Elixir.Logger"
        && builtins::provider(receiver).is_some_and(|m| std::ptr::eq(m.as_ref(), payload));
    let caller = caller_snapshot(call_meta, e, state, logger)?;
    let host = crate::macro_expand::host(e, caller.clone());
    let result = match program.run_macro(receiver, name, values, caller, Some(host)) {
        Ok(result) => result,
        Err(stop) => return failures::failure(stop, receiver, name, args.len(), call_meta),
    };
    let deprecation = match (receiver, name, args.len()) {
        (KERNEL, "sigil_R", 2) => Some((
            "deprecated_sigil",
            "~R/.../ is deprecated, use ~r/.../ instead",
        )),
        (KERNEL, "to_char_list", 1) => Some((
            "deprecated_macro",
            "Kernel.to_char_list/1 is deprecated, use Kernel.to_charlist/1 instead",
        )),
        _ => None,
    };
    if let Some((reason, message)) = deprecation {
        e.warnings
            .borrow_mut()
            .macro_warnings
            .push(crate::Diagnostic::at(
                call_meta,
                crate::worded(reason, message.to_owned()),
            ));
    }
    let Some(quoted) = result.to_term() else {
        return unsupported("a macro whose result holds a function");
    };
    let counter = e.next_counter()?;
    let linify = Linify {
        line: meta::line(call_meta),
        receiver,
        counter: &counter,
    };
    let generated = meta::is_true(call_meta, "generated");
    linify.term(&quoted, generated)
}

/// A program with `receiver`'s definitions, as `payload` holds them, and
/// those of the modules the file defined before.
fn load(receiver: &str, payload: &Term, e: &Env) -> Expanded<Program> {
    let mut program = e
        .library
        .program()
        .with_lazy_modules(Rc::clone(&e.compiled))
        .with_deterministic_map_order(!matches!(
            e.library.host,
            crate::library::HostModules::Elixir(_)
        ));
    builtins::dependencies(&mut program, receiver, payload)?;
    if let Err(stop) = program.load(receiver, payload) {
        return unsupported(format!(
            "a macro's module the evaluator cannot load: {}",
            why(stop)
        ));
    }
    Ok(program)
}

/// Snapshot the environment at the call site, before the macro can
/// introduce new imports or bindings.
pub(crate) fn caller(call_meta: &Term, e: &Env, state: Option<&ExState>) -> Expanded<Value> {
    Ok((*caller_snapshot(call_meta, e, state, false)?).clone())
}

fn caller_snapshot(
    call_meta: &Term,
    e: &Env,
    state: Option<&ExState>,
    logger: bool,
) -> Expanded<exnative_eval::program::CallerEnv> {
    let context = match e.context {
        Context::None => Value::nil(),
        Context::Match => Value::atom("match"),
        Context::Guard => Value::atom("guard"),
    };
    let function = e
        .function
        .as_ref()
        .map_or_else(Value::nil, |(name, arity)| {
            Value::tuple(vec![Value::atom(name), Value::Int(*arity as i64)])
        });
    let module = e.module.as_deref().map_or_else(Value::nil, Value::atom);
    let mut fields = vec![
        (Value::atom("__struct__"), Value::atom("Elixir.Macro.Env")),
        (Value::atom("context"), context),
        (
            Value::atom("file"),
            Value::Binary(e.file.as_bytes().to_vec()),
        ),
        (Value::atom("function"), function),
        (Value::atom("line"), Value::Int(meta::line(call_meta))),
        (Value::atom("module"), module),
    ];
    // Supply the package-relative charlist only to the bundled Logger.
    // A user's __CALLER__.file is still the original binary path.
    if logger {
        fields.push((
            Value::atom("logger_file"),
            Value::list(
                e.relative_file
                    .chars()
                    .map(|c| Value::Int(c as i64))
                    .collect(),
            ),
        ));
        fields.push((
            Value::atom("logger_app"),
            e.compiling_app
                .as_deref()
                .map_or_else(Value::nil, Value::atom),
        ));
    }
    // A nested macro sees the same hygienic keys as __ENV__. A binding
    // read selects just one atom context from this map.
    let mut variables = Vec::new();
    if let Some(state) = state {
        for (key, version) in crate::environment::variable_keys(state)? {
            let Some(key) = Value::from_term(&key) else {
                return unsupported("unrepresentable variable in __CALLER__");
            };
            variables.push((key, Value::Int(version)));
        }
    }
    fields.push((Value::atom("versioned_vars"), Value::map(variables)));
    // Keep the ordered tables in scope at this call, including only/except
    // filters. Later imports replace their Rc instead of changing the snapshot.
    let imports = [
        ("macros", e.macros.clone()),
        ("functions", e.functions.clone()),
    ];
    Ok(exnative_eval::program::CallerEnv::new(move || {
        for (name, entries) in imports {
            let terms = crate::environment::imports(&entries);
            let value = Value::from_term(&terms)
                .expect("imports contain only lists, pairs, atoms and arities");
            fields.push((Value::atom(name), value));
        }
        Value::map(fields)
    }))
}

/// `stop_generated/1` for an argument.
fn stop_generated(arg: &Term) -> Term {
    match triple(arg) {
        Some((head, arg_meta, rest)) if list(arg_meta).is_some() => Term::call(
            head.clone(),
            meta::prepend(arg_meta, "stop_generated", Term::atom("true")),
            rest.clone(),
        ),
        _ => arg.clone(),
    }
}

/// `linify_with_context_counter/3`: a macro's result marked with the
/// call's line where a node has none, the counter on each variable of the
/// macro's context, on each alias and directive and on a quote of that
/// context, and `generated` where the call was, until a node that stops
/// it.
struct Linify<'a> {
    line: i64,
    receiver: &'a str,
    counter: &'a Term,
}

/// The names `?lexical(Kind)` and `__aliases__`, which take the counter.
const COUNTED: &[&str] = &["import", "alias", "require", "__aliases__"];

impl Linify<'_> {
    fn term(&self, term: &Term, generated: bool) -> Expanded<Term> {
        if let Some((left, node_meta, right)) = triple(term)
            && list(node_meta).is_some()
        {
            let name = atom(left);
            let counted = match (name, right) {
                (Some("quote"), Term::List { items, .. }) if !items.is_empty() => {
                    meta::get(node_meta, "context") == Some(&Term::atom(self.receiver))
                }
                (Some(var), Term::Atom(context)) => var != "_" && context == self.receiver,
                (Some(lexical), Term::List { items, .. }) => {
                    !items.is_empty() && COUNTED.contains(&lexical)
                }
                _ => false,
            };
            let node_meta = if counted {
                keynew(node_meta, "counter", self.counter.clone())
            } else {
                node_meta.clone()
            };
            return self.tuple(left, &node_meta, right, generated);
        }
        match term {
            Term::Tuple(pair) if pair.len() == 2 => Ok(Term::tuple(vec![
                self.term(&pair[0], generated)?,
                self.term(&pair[1], generated)?,
            ])),
            Term::List { items, tail: None } => Ok(Term::list(
                items
                    .iter()
                    .map(|item| self.term(item, generated))
                    .collect::<Expanded<Vec<_>>>()?,
            )),
            Term::List { .. } => unsupported("a macro whose result holds an improper list"),
            other => Ok(other.clone()),
        }
    }

    /// `do_tuple_linify/6`.
    fn tuple(
        &self,
        left: &Term,
        node_meta: &Term,
        right: &Term,
        generated: bool,
    ) -> Expanded<Term> {
        let (node_meta, generated) = if meta::is_true(node_meta, "stop_generated") {
            (meta::delete(node_meta, "stop_generated"), false)
        } else if generated {
            // `elixir_utils:generated/1`.
            let first = list(node_meta).and_then(<[Term]>::first);
            let marked = if first
                == Some(&Term::tuple(vec![
                    Term::atom("generated"),
                    Term::atom("true"),
                ])) {
                node_meta.clone()
            } else {
                meta::prepend(node_meta, "generated", Term::atom("true"))
            };
            (marked, true)
        } else {
            (node_meta.clone(), false)
        };
        let node_meta = if self.line == 0 {
            node_meta
        } else {
            keynew(&node_meta, "line", Term::int(self.line))
        };
        Ok(Term::tuple(vec![
            self.term(left, generated)?,
            node_meta,
            self.term(right, generated)?,
        ]))
    }
}

/// `keynew/3`: `{key, value}` in front unless the metadata has `key`.
fn keynew(node_meta: &Term, key: &str, value: Term) -> Term {
    if meta::get(node_meta, key).is_some() {
        node_meta.clone()
    } else {
        meta::prepend(node_meta, key, value)
    }
}
