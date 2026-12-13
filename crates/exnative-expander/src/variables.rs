// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_expand.erl.

//! Variables, `^` and `_`: a variable a pattern defines or an expression
//! reads, with the version Elixir gives it, a pinned variable as it was
//! before the match, and the errors Elixir logs for each out of place.

use exnative_syntax::term::Term;

use crate::calls::expand_local_call;
use crate::expand::{Out, expand};
use crate::meta::{self, atom, triple};
use crate::quoted;
use crate::state::{Context, Env, ExState, Prematch};
use crate::unused;
use crate::{Expanded, function_error, unsupported, worded};

/// `^var`: the variable as it was before the match. Elixir logs a pin
/// outside a match, or of anything but a variable, and goes on with the
/// pin as written.
pub(crate) fn expand_pin(meta: &Term, arg: &Term, s: ExState, e: Env) -> Expanded<Out> {
    let as_written = || Term::call(Term::atom("^"), meta.clone(), Term::list(vec![arg.clone()]));
    let (Prematch::Match { read, .. } | Prematch::Bitsize { read, .. }) = &s.prematch else {
        let message = quoted::to_string(arg).map(|arg| {
            format!(
                "misplaced operator ^{arg}\n\nThe pin operator ^ is supported only inside matches or inside custom macros. Make sure you are inside a match or all necessary macros have been required"
            )
        });
        function_error(meta, &e, worded("pin_outside_of_match", message))?;
        return Ok((as_written(), s, e));
    };
    let pinned = ExState {
        prematch: Prematch::Pin,
        read: read.clone(),
        ..s.clone()
    };
    let (var, sp, _) = expand(arg, pinned, e.clone().with_context(Context::None))?;
    match triple(&var) {
        // The state from before the pin, with what the pin read marked.
        Some((Term::Atom(_), _, Term::Atom(_))) => Ok((
            Term::call(Term::atom("^"), meta.clone(), Term::list(vec![var])),
            ExState {
                unused: sp.unused,
                ..s
            },
            e,
        )),
        _ => {
            let message = quoted::to_string(arg).map(|arg| {
                format!(
                    "invalid argument for unary operator ^, expected an existing variable, got: ^{arg}"
                )
            });
            function_error(meta, &e, worded("invalid_arg_for_pin", message))?;
            Ok((as_written(), s, e))
        }
    }
}

/// `_`, which only a pattern may hold, with a version of its own; Elixir
/// logs one anywhere else and goes on with it.
pub(crate) fn expand_underscore(meta: &Term, kind: &Term, mut s: ExState, e: Env) -> Expanded<Out> {
    if e.context != Context::Match {
        let message = "invalid use of _. _ can only be used inside patterns to ignore values and cannot be used in expressions. Make sure you are inside a pattern or change it accordingly";
        function_error(meta, &e, worded("unbound_underscore", message.to_owned()))?;
    }
    let var = Term::call(
        Term::atom("_"),
        meta::prepend(meta, "version", Term::int(s.version)),
        kind.clone(),
    );
    s.version += 1;
    Ok((var, s, e))
}

/// A variable: defined by a pattern, or read with the version it has. An
/// undefined one Elixir logs, and goes on with it unversioned.
pub(crate) fn expand_var(
    name: &str,
    meta: &Term,
    kind: &Term,
    mut s: ExState,
    e: Env,
) -> Expanded<Out> {
    let unversioned = || Term::call(Term::atom(name), meta.clone(), kind.clone());
    let var = (name.to_owned(), meta::var_context(meta, kind));
    let versioned = |version: i64| {
        Term::call(
            Term::atom(name),
            meta::prepend(meta, "version", Term::int(version)),
            kind.clone(),
        )
    };
    if e.context == Context::Match {
        let Prematch::Match {
            version: prematch_version,
            ..
        } = s.prematch
        else {
            return unsupported("a variable in a pattern outside a match");
        };
        let version = match s.read.get(&var) {
            // Defined earlier in the same match: the same variable again.
            Some(&version) if version >= prematch_version => {
                unused::warn_underscored_repeat(meta, name, kind, &e);
                unused::var_used(&var, meta, kind, version, &mut s.unused);
                version
            }
            // Defined now, overriding a variable from before the match or
            // not.
            known => {
                let version = s.version;
                let overridden = known.is_some();
                unused::var_unused(&var, meta, kind, version, &mut s.unused, overridden);
                s.read.insert(var.clone(), version);
                s.version += 1;
                version
            }
        };
        if let Some(write) = s.write.as_mut() {
            write.insert(var, version);
        }
        return Ok((versioned(version), s, e));
    }
    if let Some(&version) = s.read.get(&var) {
        // In a bitstring segment's size, a variable the bitstring saw
        // defined but the match did not (one bound before the pattern
        // began, so unpinned) is an error; Elixir only warns for one it
        // knew before the match at the same version
        // (`unpinned_bitsize_var`).
        if let Prematch::Bitsize { read, original } = &s.prematch {
            match read.get(&var) {
                Some(&before) if before == version => {
                    unused::warn_unpinned_bitsize(meta, name, kind, &e);
                }
                None if original.contains_key(&var) => {
                    function_error(
                        meta,
                        &e,
                        worded("undefined_var", undefined_var(name, meta, kind)),
                    )?;
                    return Ok((unversioned(), s, e));
                }
                _ => {}
            }
        }
        unused::warn_underscored_access(meta, name, kind, &e);
        unused::var_used(&var, meta, kind, version, &mut s.unused);
        return Ok((versioned(version), s, e));
    }
    if e.context == Context::Guard {
        function_error(
            meta,
            &e,
            worded("undefined_var", undefined_var(name, meta, kind)),
        )?;
        return Ok((unversioned(), s, e));
    }
    if s.prematch == Prematch::Pin {
        let message = var_info(name, meta, kind).map(|info| {
            format!("undefined variable ^{name}. No variable {info} has been defined before the current pattern")
        });
        function_error(meta, &e, worded("undefined_var_pin", message))?;
        return Ok((unversioned(), s, e));
    }
    if meta::get(meta, "if_undefined").and_then(atom) == Some("apply") {
        return expand_local_call(name, meta, &[], s, e);
    }
    function_error(
        meta,
        &e,
        worded("undefined_var", undefined_var(name, meta, kind)),
    )?;
    Ok((unversioned(), s, e))
}

/// `elixir_utils:var_info/2` of a variable at its context
/// (`elixir_utils:var_context/2`).
fn var_info(name: &str, meta: &Term, kind: &Term) -> Option<String> {
    quoted::var_info(name, meta::get(meta, "counter").unwrap_or(kind))
}

/// The message of `{undefined_var, Name, Kind}`.
fn undefined_var(name: &str, meta: &Term, kind: &Term) -> Option<String> {
    var_info(name, meta, kind).map(|info| format!("undefined variable {info}"))
}
