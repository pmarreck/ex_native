// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_map.erl.

//! Maps, `%{...}` and `%{map | ...}`: their pairs expanded together as a
//! call's arguments are, and checked as Elixir checks them.

use std::collections::BTreeSet;

use exnative_syntax::term::Term;

use crate::expand::{Out, expand_args};
use crate::meta::{list, triple};
use crate::state::{Context, Env, ExState};
use crate::{Expanded, error};

/// `elixir_map:expand_map/4`.
pub fn expand_map(meta: &Term, args: &[Term], s: ExState, e: Env) -> Expanded<Out> {
    if let [update] = args
        && let Some((Term::Atom(bar), update_meta, parts)) = triple(update)
        && bar == "|"
        && let Some([left, right]) = list(parts)
    {
        if e.context != Context::None {
            return error("update_syntax_in_wrong_context");
        }
        let Some(pairs) = list(right) else {
            return error("not_kv_pair");
        };
        let mut all = Vec::with_capacity(pairs.len() + 1);
        all.push(left.clone());
        all.extend(pairs.iter().cloned());
        let (expanded, se, ee) = expand_args(&all, s, e)?;
        let mut expanded = expanded.into_iter();
        let left = expanded.next().unwrap_or_else(|| Term::atom("nil"));
        let right: Vec<Term> = expanded.collect();
        validate_kv(&right, &ee)?;
        let update = Term::call(
            Term::atom("|"),
            update_meta.clone(),
            Term::list(vec![left, Term::list(right)]),
        );
        return Ok((
            Term::call(Term::atom("%{}"), meta.clone(), Term::list(vec![update])),
            se,
            ee,
        ));
    }
    let (expanded, se, ee) = expand_args(args, s, e)?;
    validate_kv(&expanded, &ee)?;
    Ok((
        Term::call(Term::atom("%{}"), meta.clone(), Term::list(expanded)),
        se,
        ee,
    ))
}

/// `validate_kv/4`: every argument a pair; in a pattern, no key an
/// unpinned variable and no literal key twice. Outside a pattern Elixir
/// only warns of a repeated key.
fn validate_kv(pairs: &[Term], e: &Env) -> Expanded<()> {
    let mut used = BTreeSet::new();
    for pair in pairs {
        let Term::Tuple(items) = pair else {
            return error("not_kv_pair");
        };
        let [key, _] = items.as_slice() else {
            return error("not_kv_pair");
        };
        if e.context == Context::Match {
            validate_match_key(key)?;
            if is_literal(key) && !used.insert(format!("{key:?}")) {
                return error("repeated_key");
            }
        }
    }
    Ok(())
}

/// `validate_match_key/3`: a variable in a pattern's key must be pinned.
fn validate_match_key(key: &Term) -> Expanded<()> {
    match key {
        Term::Tuple(items) if items.len() == 3 => match triple(key) {
            Some((Term::Atom(_), _, Term::Atom(_))) => error("invalid_variable_in_map_key_match"),
            Some((Term::Atom(name), _, args)) if name == "::" => match list(args) {
                Some([left, _]) => validate_match_key(left),
                _ => Ok(()),
            },
            Some((Term::Atom(name), _, args))
                if name == "^"
                    && matches!(list(args), Some([var]) if matches!(triple(var), Some((Term::Atom(_), _, Term::Atom(_))))) =>
            {
                Ok(())
            }
            Some((Term::Atom(name), _, args))
                if name == "%{}" && list(args).is_some_and(|a| !a.is_empty()) =>
            {
                Ok(())
            }
            _ => {
                validate_match_key(&items[0])?;
                validate_match_key(&items[2])
            }
        },
        Term::Tuple(items) if items.len() == 2 => {
            validate_match_key(&items[0])?;
            validate_match_key(&items[1])
        }
        Term::List { items, .. } => items.iter().try_for_each(validate_match_key),
        _ => Ok(()),
    }
}

/// `is_literal/1` of `elixir_map`: no call or variable anywhere in it.
fn is_literal(term: &Term) -> bool {
    match term {
        Term::Tuple(items) if items.len() == 3 => false,
        Term::Tuple(items) if items.len() == 2 => items.iter().all(is_literal),
        Term::List { items, tail: None } if !items.is_empty() => items.iter().all(is_literal),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pair_of_literals_is_literal() {
        let pair = Term::Tuple(vec![Term::atom("a"), Term::int(1)]);
        assert!(is_literal(&pair));
        let var = Term::call(Term::atom("x"), Term::list(vec![]), Term::atom("nil"));
        assert!(!is_literal(&var));
    }
}
