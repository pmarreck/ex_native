// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_env.erl (reset_unused_vars/1, check_unused_vars/2,
// calculate_span/2, merge_and_check_unused_vars/3,4, is_unused_var/1,
// is_compiler_var/1 and format_error/1) and lib/elixir/src/elixir_expand.erl
// (var_unused/5, var_used/4, should_warn/1,
// maybe_warn_underscored_var_repeat/4, maybe_warn_underscored_var_access/4
// and format_error/1).

//! Unused variables, as Elixir's expansion finds them. Each variable a
//! pattern defines is unused until something reads it at that version.
//! A clause starts with no entries of its own; at its end the variables it
//! read that were defined before it are marked read for the construct
//! around it, and Elixir warns of those it defined and never read. A
//! definition warns at the end of its body.
//!
//! Elixir keeps these in a map, which `maps:fold/3` and `maps:to_list/1`
//! walk in Erlang's term order while it holds 32 keys or fewer, and in the
//! order of its keys' hashes beyond. The expander walks them in term order
//! and marks a file's warnings unsupported where a walk of more than 32
//! keys warns more than once, the one case whose order it does not follow.

use std::collections::BTreeMap;

use exnative_syntax::term::{Integer, Term};

use crate::meta;
use crate::quoted;
use crate::state::{Env, ExState, Var};
use crate::warnings::{self, Reason, file_warn};

/// A variable's entry: Elixir's `{Meta, Overridden}` while unread, `false`
/// once read.
#[derive(Clone, Debug, PartialEq)]
pub enum Use {
    /// Defined and not read: the metadata it was defined with, and whether
    /// it overrode a variable of the same name defined before the match.
    Unused { meta: Term, overridden: bool },
    /// Read.
    Used,
}

/// Elixir's `unused` field: an entry for each variable at a version. Keyed
/// by name, context and version, it iterates in Erlang's term order of the
/// keys `{{Name, Kind}, Version}` that Elixir warns for, whose context is
/// always `nil`.
pub type Unused = BTreeMap<(Var, i64), Use>;

/// Erlang's `MAP_SMALL_MAP_LIMIT`: a map of more keys iterates in hash
/// order.
const SMALL_MAP: usize = 32;

/// `elixir_expand:should_warn/1`: not for generated code.
fn should_warn(meta: &Term) -> bool {
    !meta::is_true(meta, "generated")
}

/// `elixir_expand:var_unused/5`: a variable a pattern defines, tracked only
/// when its context (`elixir_utils:var_context/2`) is `nil`.
pub(crate) fn var_unused(
    var: &Var,
    meta: &Term,
    kind: &Term,
    version: i64,
    unused: &mut Unused,
    overridden: bool,
) {
    let context = meta::get(meta, "counter").unwrap_or(kind);
    if matches!(context, Term::Atom(nil) if nil == "nil") && should_warn(meta) {
        let entry = Use::Unused {
            meta: meta.clone(),
            overridden,
        };
        unused.insert((var.clone(), version), entry);
    }
}

/// `elixir_expand:var_used/4`: a variable read at `version`, unless its
/// metadata keeps it unused; its context must be an atom, not the counter
/// of a macro's hygiene.
pub(crate) fn var_used(var: &Var, meta: &Term, kind: &Term, version: i64, unused: &mut Unused) {
    if meta::get(meta, "keep_unused").is_some() {
        return;
    }
    if matches!(meta::get(meta, "counter").unwrap_or(kind), Term::Atom(_)) {
        unused.insert((var.clone(), version), Use::Used);
    }
}

/// `elixir_env:reset_unused_vars/1`.
pub(crate) fn reset_unused_vars(mut s: ExState) -> ExState {
    s.unused = Unused::new();
    s
}

/// `elixir_env:check_unused_vars/2`: a warning for each variable defined
/// and never read.
pub(crate) fn check_unused_vars(s: &ExState, e: &Env) {
    let mut warned = 0;
    for ((var, _), entry) in &s.unused {
        if let Use::Unused { meta, overridden } = entry
            && is_unused_var(&var.0)
        {
            warn_unused(&calculate_span(meta, &var.0, e), e, &var.0, *overridden);
            warned += 1;
        }
    }
    hash_order(s.unused.len(), warned, e);
}

/// `elixir_env:merge_and_check_unused_vars/3`: the state `after` a clause,
/// with the variables of the state `before` it. Each variable the clause
/// read that `before` knew at that version or later is marked read in
/// `before`'s entries; each the clause defined and never read is warned of.
pub(crate) fn merge_and_check_unused_vars(after: ExState, before: ExState, e: &Env) -> ExState {
    let mut merged = before.unused;
    let mut warned = 0;
    for ((var, version), entry) in &after.unused {
        match entry {
            Use::Used => {
                if before
                    .read
                    .get(var)
                    .is_some_and(|current| version <= current)
                {
                    merged.insert((var.clone(), *version), Use::Used);
                }
            }
            Use::Unused { meta, overridden } => {
                if is_unused_var(&var.0) {
                    warn_unused(meta, e, &var.0, *overridden);
                    warned += 1;
                }
            }
        }
    }
    hash_order(after.unused.len(), warned, e);
    ExState {
        read: before.read,
        write: before.write,
        unused: merged,
        ..after
    }
}

/// Marks the file's warnings unsupported when a walk of more than 32 keys,
/// which Elixir makes in hash order, warned more than once.
fn hash_order(keys: usize, warned: usize, e: &Env) {
    if keys > SMALL_MAP && warned > 1 {
        warnings::unsupported(
            e,
            "warnings of unused variables from a map of more than 32 keys, in its hash order",
        );
    }
}

/// `elixir_env:calculate_span/2`: the metadata with the end of the name,
/// counted in grapheme clusters (`string:length/1`), which the expander
/// counts for ASCII names alone.
fn calculate_span(meta: &Term, name: &str, e: &Env) -> Term {
    let Some(Term::Integer(Integer::Small(column))) = meta::get(meta, "column") else {
        return meta.clone();
    };
    if !name.is_ascii() {
        warnings::unsupported(e, "the span of a variable whose name is not ASCII");
    }
    let end = column + name.chars().count() as i64;
    let span = Term::tuple(vec![Term::int(meta::line(meta)), Term::int(end)]);
    meta::prepend(meta, "span", span)
}

/// `elixir_env:is_unused_var/1`: a name not underscored, or one of the
/// compiler's, such as `__MODULE__`, written wrong.
fn is_unused_var(name: &str) -> bool {
    match name.strip_prefix('_') {
        Some(rest) => is_compiler_var(rest),
        None => true,
    }
}

/// `elixir_env:is_compiler_var/1`: uppercase letters and underscores
/// ending in an underscore.
fn is_compiler_var(rest: &str) -> bool {
    !rest.is_empty()
        && rest.ends_with('_')
        && rest
            .bytes()
            .all(|byte| byte == b'_' || byte.is_ascii_uppercase())
}

/// `{unused_var, Name, Overridden}`, worded as `elixir_env:format_error/1`.
fn warn_unused(meta: &Term, e: &Env, name: &str, overridden: bool) {
    let message = if name.starts_with('_') {
        format!(
            "unknown compiler variable \"{name}\" (expected one of __MODULE__, __ENV__, __DIR__, __CALLER__, __STACKTRACE__)"
        )
    } else if name.starts_with('&') {
        format!(
            "variable \"{name}\" is unused (this might happen when using a capture argument as a pattern)"
        )
    } else if overridden {
        format!(
            "variable \"{name}\" is unused (there is a variable with the same name in the context, use the pin operator (^) to match on it or prefix this variable with underscore if it is not meant to be used)"
        )
    } else {
        format!(
            "variable \"{name}\" is unused (if the variable is not meant to be used, prefix it with an underscore)"
        )
    };
    file_warn(meta, e, Reason::UnusedVar, message);
}

/// `maybe_warn_underscored_var_repeat/4`: an underscored variable a
/// pattern holds again.
pub(crate) fn warn_underscored_repeat(meta: &Term, name: &str, kind: &Term, e: &Env) {
    if should_warn(meta)
        && name.starts_with('_')
        && let Some(info) = quoted::var_info(name, kind)
    {
        let message = format!(
            "the underscored variable {info} appears more than once in a match. This means the pattern will only match if all \"{name}\" bind to the same value. If this is the intended behaviour, please remove the leading underscore from the variable name, otherwise give the variables different names"
        );
        file_warn(meta, e, Reason::UnderscoredVarRepeat, message);
    }
}

/// `maybe_warn_underscored_var_access/4`: an underscored variable read.
pub(crate) fn warn_underscored_access(meta: &Term, name: &str, kind: &Term, e: &Env) {
    if matches!(kind, Term::Atom(nil) if nil == "nil") && should_warn(meta) && name.starts_with('_')
    {
        let message = format!(
            "the underscored variable \"{name}\" is used after being set. A leading underscore indicates that the value of the variable should be ignored. If this is intended please rename the variable to remove the underscore"
        );
        file_warn(meta, e, Reason::UnderscoredVarAccess, message);
    }
}

/// `{unpinned_bitsize_var, Name, Kind}`: a variable from before the match
/// read unpinned in a segment's size.
pub(crate) fn warn_unpinned_bitsize(meta: &Term, name: &str, kind: &Term, e: &Env) {
    if let Some(info) = quoted::var_info(name, kind) {
        let message = format!(
            "the variable {info} is accessed inside size(...) of a bitstring but it was defined outside of the match. You must precede it with the pin operator"
        );
        file_warn(meta, e, Reason::UnpinnedBitsizeVar, message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::warnings::Warnings;

    #[test]
    fn names_elixir_warns_of_are_those_not_underscored_and_misspelled_compiler_ones() {
        assert!(is_unused_var("x"));
        assert!(!is_unused_var("_x"));
        assert!(!is_unused_var("_"));
        assert!(is_unused_var("__"));
        assert!(is_unused_var("__MODULE_"));
        assert!(is_unused_var("__FOO__"));
        assert!(!is_unused_var("__foo__"));
        assert!(!is_unused_var("_Foo"));
    }

    fn at(line: i64, column: i64) -> Term {
        let pair = |key: &str, value: i64| Term::tuple(vec![Term::atom(key), Term::int(value)]);
        Term::list(vec![pair("line", line), pair("column", column)])
    }

    /// Defines `count` unread variables named `v00`, `v01`, ... in a fresh
    /// state and warns of them as a definition's end does.
    fn warn_of(count: i64) -> Warnings {
        let e = Env::new("t.ex");
        let mut s = ExState::new();
        for version in 0..count {
            let var = (
                format!("v{version:02}"),
                crate::meta::VarContext::Atom("nil".into()),
            );
            let meta = at(1, 1 + 4 * version);
            var_unused(
                &var,
                &meta,
                &Term::atom("nil"),
                version,
                &mut s.unused,
                false,
            );
        }
        check_unused_vars(&s, &e);
        e.warnings.take()
    }

    #[test]
    fn a_walk_of_more_than_32_keys_that_warns_more_than_once_is_unordered() {
        let small = warn_of(32);
        assert_eq!(small.unsupported, None);
        assert_eq!(small.list.len(), 32);
        assert!(
            small
                .list
                .windows(2)
                .all(|pair| pair[0].column < pair[1].column)
        );
        let large = warn_of(33);
        assert!(
            large
                .unsupported
                .is_some_and(|why| why.contains("hash order"))
        );
    }

    #[test]
    fn a_span_ends_after_an_ascii_name_and_leaves_any_other_unsupported() {
        let e = Env::new("t.ex");
        let mut s = ExState::new();
        let nil = Term::atom("nil");
        var_unused(
            &(
                "name".to_owned(),
                crate::meta::VarContext::Atom("nil".into()),
            ),
            &at(3, 7),
            &nil,
            0,
            &mut s.unused,
            false,
        );
        check_unused_vars(&s, &e);
        let warnings = e.warnings.take();
        assert_eq!(warnings.list[0].span, Some((3, 11)));
        assert_eq!(warnings.unsupported, None);
        let e = Env::new("t.ex");
        let mut s = ExState::new();
        var_unused(
            &(
                "nāme".to_owned(),
                crate::meta::VarContext::Atom("nil".into()),
            ),
            &at(3, 7),
            &nil,
            0,
            &mut s.unused,
            false,
        );
        check_unused_vars(&s, &e);
        assert!(
            e.warnings
                .take()
                .unsupported
                .is_some_and(|why| why.contains("not ASCII"))
        );
    }
}
