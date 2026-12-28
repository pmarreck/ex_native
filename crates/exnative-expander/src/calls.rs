// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_expand.erl.

//! Calls, as `elixir_expand:expand/3` expands them: a local call, to an
//! imported function or one of the module's, a remote call and an
//! anonymous function's call.

use exnative_syntax::term::Term;

use crate::at_macro;
use crate::dispatch::{self, Import};
use crate::expand::{Out, expand, expand_args, expand_args_from, mapfold_expand};
use crate::macros;
use crate::meta::{self, atom, list, triple};
use crate::quoted;
use crate::rewrite;
use crate::scope::assert_no_match_or_guard_scope;
use crate::state::{Context, Env, ExState, Prematch};
use crate::{Expanded, file_error, function_error, module_error, unsupported, worded};

fn is_module_def_in_code(name: &str, meta: &Term, arity: usize, e: &Env) -> bool {
    if e.module.is_none()
        || e.function.is_some()
        || e.context != Context::None
        || !crate::kernel_macros::defines_function(name)
        || !matches!(arity, 1 | 2)
    {
        return false;
    }
    // A quote can bind Kernel.def even if its caller excluded that import.
    if let Some(receiver) = dispatch::quoted_receiver(meta, arity) {
        return atom(receiver) == Some("Elixir.Kernel");
    }
    !macros::is_local_macro(name, arity, e)
        && e.macros.iter().any(|(m, list)| {
            m == "Elixir.Kernel" && list.iter().any(|(n, a)| n == name && *a == arity)
        })
        && !e
            .functions
            .iter()
            .any(|(_, list)| list.iter().any(|(n, a)| n == name && *a == arity))
}

/// A local call: to an imported function, as a remote call, or to a
/// function of the module.
pub(crate) fn expand_local_call(
    name: &str,
    meta: &Term,
    args: &[Term],
    s: ExState,
    e: Env,
) -> Expanded<Out> {
    if is_module_def_in_code(name, meta, args.len(), &e) {
        crate::definitions::fragments::expand_in_code(name, meta, args, s, e, false)
    } else {
        expand_local_call_inner(name, meta, args, s, e)
    }
}

fn expand_local_call_inner(
    name: &str,
    meta: &Term,
    args: &[Term],
    s: ExState,
    e: Env,
) -> Expanded<Out> {
    if args.is_empty()
        && let Some(pair) = &e.config_env
    {
        let (environment, target) = pair.as_ref();
        let value = match name {
            "config_env" => Some(environment),
            "config_target" => Some(target),
            _ => None,
        };
        if let Some(value) = value {
            return Ok((Term::atom(value), s, e));
        }
    }
    if args.len() == 1
        && let Some(kind) = meta::get(meta, "ambiguous_op")
        && let Some(context) = meta::atom(kind)
        && s.read
            .contains_key(&(name.to_owned(), meta::VarContext::Atom(context.into())))
    {
        let message = quoted::to_string(&args[0]).map(|arg| {
            format!(
                "\"{name} {arg}\" looks like a function call but there is a variable named \"{name}\". If you want to perform a function call, use parentheses:\n\n    {name}({arg})\n\nIf you want to perform an operation on the variable {name}, use spaces around the unary operator"
            )
        });
        return file_error(meta, worded("op_ambiguity", message));
    }
    let arity = args.len();
    let import = match dispatch::dispatch_quoted(meta, name, arity, &e) {
        Some(import) => import?,
        None => {
            let import = dispatch::dispatch_import(meta, name, arity, &e)?;
            // `expand_import/7`: an import and a macro the module defines
            // of one name and arity conflict.
            if import != Import::Local && macros::is_local_macro(name, arity, &e) {
                return unsupported("an import that conflicts with a macro the module defines");
            }
            import
        }
    };
    match import {
        Import::Function { receiver, name } => {
            let sl = s.clone().prepare_write(&e);
            expand_remote(&Term::atom(&receiver), meta, &name, meta, args, s, sl, e)
        }
        Import::Macro { .. } => at_macro::expand_call(meta, args, s, e),
        Import::Defined { receiver, payload } => {
            macros::expand_macro(meta, &receiver, &payload, name, args, true, s, e)
        }
        Import::Local if macros::is_local_macro(name, arity, &e) => {
            macros::expand_local(meta, name, args, s, e)
        }
        Import::Local => {
            if e.function.is_none() {
                let message = format!(
                    "undefined function {name}/{} (there is no such import)",
                    args.len()
                );
                return file_error(meta, worded("undefined_function", message));
            }
            // `expand_local/5` logs a local call in a pattern or a guard,
            // and expands on.
            if e.context != Context::None {
                let context = match (e.context, &s.prematch) {
                    (Context::Match, _) => "match",
                    (_, Prematch::Bitsize { .. }) => "bitstring size specifier",
                    _ => "guard",
                };
                let call = Term::call(Term::atom(name), meta.clone(), Term::list(args.to_vec()));
                let message = quoted::to_string(&call).map(|call| {
                    format!(
                        "cannot find or invoke local {name}/{} inside a {context}. Only macros can be invoked inside a {context} and they must be defined before their invocation. Called as: {call}",
                        args.len()
                    )
                });
                module_error(meta, &e, worded("invalid_local_invocation", message))?;
            }
            let (args, s, e) = expand_args(args, s, e)?;
            Ok((
                Term::call(Term::atom(name), meta.clone(), Term::list(args)),
                s,
                e,
            ))
        }
    }
}

/// A call whose name is a dot: remote, `left.right(args)`, or anonymous,
/// `fun.(args)`.
pub(crate) fn expand_dot_call(
    dot: &Term,
    meta: &Term,
    args: &[Term],
    s: ExState,
    e: Env,
) -> Expanded<Out> {
    let call = || Term::call(dot.clone(), meta.clone(), Term::list(args.to_vec()));
    let Some((Term::Atom(dot_name), dot_meta, dot_args)) = triple(dot) else {
        return file_error(meta, worded("invalid_call", invalid_call(&call())));
    };
    if dot_name != "." {
        return file_error(meta, worded("invalid_call", invalid_call(&call())));
    }
    match list(dot_args) {
        Some([left, Term::Atom(right)]) if matches!(left, Term::Tuple(_) | Term::Atom(_)) => {
            if let Some((name, env_meta, kind)) = triple(left)
                && atom(name) == Some("__ENV__")
                && atom(kind).is_some()
                && args.is_empty()
                && meta::is_true(meta, "no_parens")
            {
                return Ok((crate::environment::field(right, env_meta, &s, &e)?, s, e));
            }
            let sl = s.clone().prepare_write(&e);
            let (left, sl, el) = expand(left, sl, e)?;
            match atom(&left) {
                Some(receiver) => {
                    // A macro can return a list of quoted blocks, each
                    // containing a qualified declaration. These are
                    // expressions, outside the module's top-level collector.
                    // A resolved Kernel call is independent of local imports.
                    if receiver == "Elixir.Kernel"
                        && el.module.is_some()
                        && el.function.is_none()
                        && el.context == Context::None
                        && crate::kernel_macros::defines_function(right)
                        && matches!(args.len(), 1 | 2)
                    {
                        return crate::definitions::fragments::expand_in_code(
                            right, meta, args, s, el, true,
                        );
                    }
                    if receiver == "Elixir.Application"
                        && el.settings.is_some()
                        && el.function.is_none()
                        && matches!(
                            (right.as_str(), args.len()),
                            ("compile_env", 2 | 3) | ("compile_env!", 2)
                        )
                    {
                        return crate::settings::compile_env(meta, right, args, s, el);
                    }
                    if let Some(payload) =
                        macros::required_macro(meta, receiver, right, args.len(), &el)
                    {
                        return macros::expand_macro(
                            meta, receiver, &payload, right, args, false, s, el,
                        );
                    }
                    let (receiver, right) =
                        dispatch::dispatch_require(meta, receiver, right, args.len(), &el)?;
                    expand_remote(
                        &Term::atom(&receiver),
                        dot_meta,
                        &right,
                        meta,
                        args,
                        s,
                        sl,
                        el,
                    )
                }
                None => expand_remote(&left, dot_meta, right, meta, args, s, sl, el),
            }
        }
        Some([fun]) => {
            assert_no_match_or_guard_scope(meta, "anonymous call", &s, &e)?;
            let mut all = vec![fun.clone()];
            all.extend(args.iter().cloned());
            let (mut all, s, e) = expand_args(&all, s, e)?;
            let fun = all.remove(0);
            let dot = Term::call(Term::atom("."), dot_meta.clone(), Term::list(vec![fun]));
            Ok((Term::call(dot, meta.clone(), Term::list(all)), s, e))
        }
        _ => file_error(meta, worded("invalid_call", invalid_call(&call()))),
    }
}

/// `expand_remote/8`: the call to `receiver.right(args)` once the receiver
/// is expanded, `sl` being the state after it.
#[allow(clippy::too_many_arguments)]
fn expand_remote(
    receiver: &Term,
    dot_meta: &Term,
    right: &str,
    meta: &Term,
    args: &[Term],
    s: ExState,
    sl: ExState,
    e: Env,
) -> Expanded<Out> {
    if !matches!(receiver, Term::Atom(_) | Term::Tuple(_)) {
        let dot = Term::call(
            Term::atom("."),
            dot_meta.clone(),
            Term::list(vec![receiver.clone(), Term::atom(right)]),
        );
        let call = Term::call(dot, meta.clone(), Term::list(args.to_vec()));
        return file_error(meta, worded("invalid_call", invalid_call(&call)));
    }
    match e.context {
        Context::Guard if matches!(receiver, Term::Tuple(_)) => {
            // Elixir logs `map.field()` in a guard and goes on with it as
            // the field's read.
            if !meta::is_true(meta, "no_parens") {
                let context = match s.prematch {
                    Prematch::Bitsize { .. } => "bitstring size specifier",
                    _ => "guard",
                };
                let message = quoted::to_string(receiver).map(|map| {
                    format!(
                        "cannot invoke remote function inside a {context}. If you want to do a map lookup instead, please remove parens from {map}.{right}()"
                    )
                });
                function_error(meta, &e, worded("parens_map_lookup", message))?;
            }
            Ok((
                rewrite::remote(dot_meta, receiver.clone(), right, meta, vec![]),
                sl,
                e,
            ))
        }
        Context::None => {
            let (args, sa, ea) = expand_args_from(args, sl, &s, e)?;
            let rewritten = rewrite::rewrite(receiver, dot_meta, right, meta, args);
            Ok((rewritten, sa.close_write(&s), ea))
        }
        context => {
            if atom(receiver) == Some("erlang")
                && let [number] = args
                && meta::is_number(number)
            {
                match right {
                    "+" => return Ok((number.clone(), sl, e)),
                    "-" => return Ok((meta::negate(number), sl, e)),
                    _ => {}
                }
            }
            let (args, sa, ea) = mapfold_expand(args, sl, e)?;
            match context {
                Context::Match
                    if atom(receiver) == Some("erlang") && right == "++" && args.len() == 2 =>
                {
                    Ok((append_pattern(meta, &args[0], &args[1])?, sa, ea))
                }
                Context::Match => {
                    let message = rewrite::invalid_match(receiver, right, args.len(), &ea);
                    file_error(meta, worded("invalid_match", message))
                }
                _ => {
                    let context = match s.prematch {
                        Prematch::Bitsize { .. } => "bitstring size specifier",
                        _ => "guard",
                    };
                    let rewritten =
                        rewrite::guard(receiver, dot_meta, right, meta, args, (&ea, context))?;
                    Ok((rewritten, sa, ea))
                }
            }
        }
    }
}

/// The message of `{invalid_call, Call}`.
pub(crate) fn invalid_call(call: &Term) -> Option<String> {
    quoted::to_string(call).map(|call| format!("invalid call {call}"))
}

/// A proper list prefix in a pattern becomes a list with its last
/// element joined to the suffix. Preserve the operator's location on
/// the cons, including when the right side is itself another list.
fn append_pattern(meta: &Term, prefix: &Term, suffix: &Term) -> Expanded<Term> {
    if let Some(items) = list(prefix) {
        let Some((last, before)) = items.split_last() else {
            return Ok(suffix.clone());
        };
        if !matches!(triple(last), Some((op, _, _)) if atom(op) == Some("|")) {
            let mut result = before.to_vec();
            result.push(Term::call(
                Term::atom("|"),
                meta.clone(),
                Term::list(vec![last.clone(), suffix.clone()]),
            ));
            return Ok(Term::list(result));
        }
    }
    let message = quoted::to_string(prefix).map(|prefix| format!(
        "invalid argument for ++ operator inside a match, expected a literal proper list, got: {prefix}"
    ));
    file_error(meta, worded("invalid_match_append", message))
}
