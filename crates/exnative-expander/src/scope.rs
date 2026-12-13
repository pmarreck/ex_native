// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_expand.erl.

//! The forms a pattern or a guard may not hold, as Elixir refuses them:
//! each stops the file (`elixir_errors:file_error/4`).

use exnative_syntax::term::Term;

use crate::state::{Context, Env, ExState, Prematch};
use crate::{Expanded, file_error, worded};

/// `assert_no_match_or_guard_scope/4`.
pub fn assert_no_match_or_guard_scope(
    meta: &Term,
    kind: &str,
    s: &ExState,
    e: &Env,
) -> Expanded<()> {
    assert_no_match_scope(meta, kind, e)?;
    assert_no_guard_scope(meta, kind, s, e)
}

/// `assert_no_match_scope/3`.
pub fn assert_no_match_scope(meta: &Term, kind: &str, e: &Env) -> Expanded<()> {
    if e.context == Context::Match {
        return file_error(
            meta,
            worded(
                "invalid_pattern_in_match",
                format!("invalid pattern in match, {kind} is not allowed in matches"),
            ),
        );
    }
    Ok(())
}

/// `assert_no_guard_scope/4`: in a bitstring segment's size, which a
/// pattern expands as a guard, the error names the size.
pub fn assert_no_guard_scope(meta: &Term, kind: &str, s: &ExState, e: &Env) -> Expanded<()> {
    if e.context != Context::Guard {
        return Ok(());
    }
    match s.prematch {
        Prematch::Bitsize { .. } => file_error(
            meta,
            worded(
                "invalid_expr_in_bitsize",
                format!(
                    "{kind} is not allowed inside a bitstring size specifier. The size specifier in matches works like guards. To learn more about guards, visit: https://hexdocs.pm/elixir/patterns-and-guards.html#guards"
                ),
            ),
        ),
        _ => file_error(
            meta,
            worded(
                "invalid_expr_in_guard",
                format!(
                    "invalid expression in guards, {kind} is not allowed in guards. To learn more about guards, visit: https://hexdocs.pm/elixir/patterns-and-guards.html#guards"
                ),
            ),
        ),
    }
}
