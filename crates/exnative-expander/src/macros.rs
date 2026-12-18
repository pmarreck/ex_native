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

use exnative_eval::{Program, Stop as Stopped, Value};
use exnative_syntax::diff::elixir_like;
use exnative_syntax::term::{Integer, Term};

use crate::expand::{Out, expand};
use crate::kernel_source::{self, KERNEL};
use crate::meta::{self, atom, list, triple};
use crate::state::{Context, Env, ExState};
use crate::{Expanded, unsupported};

/// Integer's parity guards use the same defguard path as user modules.
/// Evaluate the operand once in expressions, inline it in guards, and
/// let project definitions take precedence over built-in macros.
pub(crate) fn external_payload(receiver: &str, e: &Env) -> Option<Rc<Term>> {
    if let Some(payload) = e.compiled.get(receiver) {
        return Some(payload.clone());
    }
    if receiver != "Elixir.Integer"
        || e.loaded.contains_key(receiver)
        || e.module.as_deref() == Some(receiver)
    {
        return None;
    }
    thread_local! {
        static INTEGER: Option<Rc<Term>> = integer_guards();
    }
    INTEGER.with(Clone::clone)
}

fn integer_guards() -> Option<Rc<Term>> {
    use crate::definitions::{self, Expansion};
    use exnative_syntax::parse::{Options, string_to_quoted};
    let source = r#"
      defmodule Integer do
        defguard is_odd(n) when is_integer(n) and :erlang.band(n, 1) == 1
        defguard is_even(n) when is_integer(n) and :erlang.band(n, 1) == 0
      end
    "#;
    let file = "integer_guards.ex";
    let forms = string_to_quoted(
        source,
        file,
        Options {
            columns: true,
            token_metadata: false,
        },
    )
    .ok()?;
    let Expansion::Modules { modules, .. } = definitions::expand_in(&forms, Env::new(file)).ok()?
    else {
        return None;
    };
    modules
        .into_iter()
        .find(|m| m.name == "Elixir.Integer")?
        .payload
        .ok()
        .map(Rc::new)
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
    let quoted = local_quoted(call_meta, name, args, &e)?;
    expand(&quoted, s, e)
}

pub(crate) fn local_quoted(call_meta: &Term, name: &str, args: &[Term], e: &Env) -> Expanded<Term> {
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
        None,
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
    let state = (receiver == KERNEL && name == "binding").then_some(&s);
    let quoted = run_quoted(
        call_meta, receiver, payload, name, args, imported, &e, state,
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
    let caller = caller(call_meta, e, state);
    let host = crate::macro_expand::host(e, &caller);
    let result = match program.run_macro(receiver, name, values, caller, Some(host)) {
        Ok(result) => result,
        Err(Stopped::Raised {
            class: exnative_eval::Class::Error,
            reason: Value::Map(fields),
            ..
        }) if exnative_eval::value::get(&fields, &Value::atom("__exception__"))
            .is_some_and(|tag| matches!(tag, Value::Atom(name) if name == "true"))
            && matches!(exnative_eval::value::get(&fields, &Value::atom("__struct__")),
                Some(Value::Atom(name)) if name == "Elixir.RuntimeError") =>
        {
            let Some(Value::Binary(bytes)) =
                exnative_eval::value::get(&fields, &Value::atom("message"))
            else {
                return crate::raise("Elixir.RuntimeError");
            };
            let module = "Elixir.RuntimeError".to_owned();
            let mut detail = crate::Diagnostic::at(call_meta, module.clone());
            detail.message = Some(format!(
                "** (RuntimeError) {}",
                String::from_utf8_lossy(bytes)
            ));
            return Err(crate::Stop::Raised(crate::Exception {
                module,
                detail: Some(Box::new(detail)),
            }));
        }
        Err(Stopped::Raised {
            class: exnative_eval::Class::Error,
            reason: Value::Atom(reason),
            ..
        }) if receiver == KERNEL
            && matches!(
                (name, reason.as_str()),
                ("sigil_r" | "sigil_R", "Elixir.Regex.CompileError")
                    | (
                        "get_in"
                            | "pop_in"
                            | "..//"
                            | "sigil_D"
                            | "sigil_T"
                            | "sigil_N"
                            | "sigil_U",
                        "Elixir.ArgumentError"
                    )
            ) =>
        {
            return crate::raise(&reason);
        }
        Err(stop) => {
            return unsupported(format!(
                "cannot evaluate {receiver}.{name}/{arity}: {}",
                why(stop),
                arity = args.len()
            ));
        }
    };
    if receiver == KERNEL && name == "sigil_R" && args.len() == 2 {
        e.warnings
            .borrow_mut()
            .macro_warnings
            .push(crate::Diagnostic::at(
                call_meta,
                crate::worded(
                    "deprecated_sigil",
                    "~R/.../ is deprecated, use ~r/.../ instead".to_owned(),
                ),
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
    let mut program = e.library.program();
    for (module, compiled) in e.compiled.iter() {
        if module != receiver
            && let Err(stop) = program.load(module, compiled)
        {
            return unsupported(format!("a module the evaluator cannot load: {}", why(stop)));
        }
    }
    if let Err(stop) = program.load(receiver, payload) {
        return unsupported(format!(
            "a macro's module the evaluator cannot load: {}",
            why(stop)
        ));
    }
    Ok(program)
}

/// `__CALLER__`, the environment of the call a macro runs for: as much of
/// `Macro.Env` as the macros here read, its context, file, function, line
/// and module.
fn caller(call_meta: &Term, e: &Env, state: Option<&ExState>) -> Value {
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
    // Only the built-in binding macro requests these keys. ExState.read
    // is ordered by name, then context. Selecting one literal context
    // leaves the keys in the order binding/1 returns. Hygiene counters
    // have no atom context and cannot appear in this public list.
    if let Some(state) = state {
        let entries = state
            .read
            .keys()
            .filter_map(|(name, context)| {
                let context = context.strip_prefix(':')?;
                Some(Value::tuple(vec![Value::atom(name), Value::atom(context)]))
            })
            .collect();
        fields.push((
            Value::atom("exnative_visible_variables"),
            Value::list(entries),
        ));
    }
    Value::map(fields)
}

fn why(stop: Stopped) -> String {
    match stop {
        Stopped::Unsupported(why) => why,
        Stopped::Raised { reason, .. } => match reason.to_term() {
            Some(reason) => format!("it raises {}", elixir_like(&reason)),
            None => "it raises".to_owned(),
        },
    }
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
