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
use crate::meta::{atom, list, triple};
use crate::quoted;
use crate::state::{Context, Env, ExState};
use crate::structs;
use crate::warnings::{Reason, file_warn_in_file};
use crate::{Expanded, file_error, function_error, unsupported, worded};

/// `elixir_map:expand_map/4`.
pub fn expand_map(meta: &Term, args: &[Term], s: ExState, e: Env) -> Expanded<Out> {
    if let [update] = args
        && let Some((Term::Atom(bar), update_meta, parts)) = triple(update)
        && bar == "|"
        && let Some([left, right]) = list(parts)
    {
        if e.context != Context::None {
            let context = if e.context == Context::Match {
                "match"
            } else {
                "guard"
            };
            let map = Term::call(Term::atom("%{}"), meta.clone(), Term::list(args.to_vec()));
            let message = quoted::to_string(&map)
                .map(|map| format!("cannot use map/struct update syntax in {context}, got: {map}"));
            return file_error(meta, worded("update_syntax_in_wrong_context", message));
        }
        let Some(pairs) = list(right) else {
            return file_error(meta, "not_kv_pair");
        };
        let mut all = Vec::with_capacity(pairs.len() + 1);
        all.push(left.clone());
        all.extend(pairs.iter().cloned());
        let (expanded, se, ee) = expand_args(&all, s, e)?;
        let mut expanded = expanded.into_iter();
        let left = expanded.next().unwrap_or_else(|| Term::atom("nil"));
        let right: Vec<Term> = expanded.collect();
        validate_kv(meta, &right, pairs, &ee)?;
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
    validate_kv(meta, &expanded, args, &ee)?;
    Ok((
        Term::call(Term::atom("%{}"), meta.clone(), Term::list(expanded)),
        se,
        ee,
    ))
}

/// `elixir_map:expand_struct/5`: `%Name{...}` in a pattern, and a
/// struct's update. A struct built outside a pattern needs the struct's
/// fields and their defaults, which are not supported yet.
pub fn expand_struct(meta: &Term, left: &Term, right: &Term, s: ExState, e: Env) -> Expanded<Out> {
    let non_map = || {
        quoted::to_string(right)
            .map(|right| format!("expected struct to be followed by a map, got: {right}"))
    };
    let Some((Term::Atom(map), map_meta, map_args)) = triple(right) else {
        return file_error(meta, worded("non_map_after_struct", non_map()));
    };
    let Some(map_args) = list(map_args).filter(|_| map == "%{}") else {
        return file_error(meta, worded("non_map_after_struct", non_map()));
    };
    let clean = Term::call(
        Term::atom("%{}"),
        map_meta.clone(),
        Term::list(delete_struct_key(meta, map_args, &e)),
    );
    let context = e.context;
    let (expanded, se, ee) = expand_args(&[left.clone(), clean], s, e)?;
    let [name, map] = <[Term; 2]>::try_from(expanded).map_err(|_| {
        crate::Stop::Unsupported("a struct whose name and map did not expand as two".into())
    })?;
    let node = |name: Term, map: Term| {
        Term::call(Term::atom("%"), meta.clone(), Term::list(vec![name, map]))
    };
    if !matches!(name, Term::Atom(_)) {
        let is_var = |term: &Term| matches!(triple(term), Some((Term::Atom(_), _, Term::Atom(_))));
        let pinned_var = matches!(triple(&name), Some((Term::Atom(pin), _, args)) if pin == "^" && matches!(list(args), Some([var]) if is_var(var)));
        return match context {
            Context::Match if is_var(&name) || pinned_var => Ok((node(name, map), se, ee)),
            Context::Match => {
                let message = quoted::to_string(&name).map(|name| {
                    format!("expected struct name in a match to be a compile time atom, alias or a variable, got: {name}")
                });
                file_error(meta, worded("invalid_struct_name_in_match", message))
            }
            _ => {
                let message = quoted::to_string(&name).map(|name| {
                    format!("expected struct name to be a compile time atom or alias, got: {name}")
                });
                file_error(meta, worded("invalid_struct_name", message))
            }
        };
    }
    let assocs = match triple(&map).and_then(|(_, _, args)| list(args)) {
        Some([update]) if matches!(triple(update), Some((Term::Atom(bar), _, _)) if bar == "|") => {
            match triple(update).and_then(|(_, _, parts)| list(parts)) {
                Some([_, assocs]) => list(assocs).unwrap_or_default().to_vec(),
                _ => Vec::new(),
            }
        }
        Some(assocs) if context == Context::Match => assocs.to_vec(),
        Some(assocs) => return build_struct(meta, name, &map, assocs, se, ee),
        None => return file_error(meta, worded("non_map_after_struct", non_map())),
    };
    assert_struct_keys(meta, &assocs, &ee)?;
    if ee.function.is_none() && matches!(ee.library.host, crate::library::HostModules::Elixir(_)) {
        return unsupported("a struct outside a function, whose keys Elixir checks");
    }
    Ok((node(name, map), se, ee))
}

/// A struct built outside a pattern: `load_struct/4`'s defaults for the
/// fields not given, sorted, then the given pairs, as Elixir writes it.
fn build_struct(
    meta: &Term,
    name: Term,
    map: &Term,
    assocs: &[Term],
    s: ExState,
    e: Env,
) -> Expanded<Out> {
    assert_struct_keys(meta, assocs, &e)?;
    let Term::Atom(module) = &name else {
        return file_error(meta, "invalid_struct_name");
    };
    if e.module.as_deref() == Some(module.as_str())
        && e.struct_fields.borrow().is_none()
        && !matches!(e.library.host, crate::library::HostModules::Bootstrap)
    {
        return unsupported("a struct of the module being defined, which needs its defstruct");
    }
    let given: Vec<&str> = assocs
        .iter()
        .filter_map(|assoc| match assoc {
            Term::Tuple(pair) if pair.len() == 2 => atom(&pair[0]),
            _ => None,
        })
        .collect();
    let mut args = structs::defaults(module, &given, &e)?;
    args.extend(assocs.iter().cloned());
    let map_meta =
        triple(map).map_or_else(|| Term::list(vec![]), |(_, map_meta, _)| map_meta.clone());
    let built = Term::call(Term::atom("%{}"), map_meta, Term::list(args));
    Ok((
        Term::call(Term::atom("%"), meta.clone(), Term::list(vec![name, built])),
        s,
        e,
    ))
}

/// `delete_struct_key/3`: a `__struct__` key given to a struct is
/// ignored, as Elixir warns.
fn delete_struct_key(meta: &Term, args: &[Term], e: &Env) -> Vec<Term> {
    if let [update] = args
        && let Some((Term::Atom(bar), bar_meta, parts)) = triple(update)
        && bar == "|"
        && let Some([left, assocs]) = list(parts)
    {
        let assocs = Term::list(delete_struct_key_assoc(
            meta,
            list(assocs).unwrap_or_default(),
            e,
        ));
        return vec![Term::call(
            Term::atom("|"),
            bar_meta.clone(),
            Term::list(vec![left.clone(), assocs]),
        )];
    }
    delete_struct_key_assoc(meta, args, e)
}

/// `delete_struct_key_assoc/3`, `lists:keytake('__struct__', 1, Assocs)`:
/// the first such pair removed, warned of with the file alone.
fn delete_struct_key_assoc(meta: &Term, assocs: &[Term], e: &Env) -> Vec<Term> {
    let is_struct_key = |term: &Term| matches!(term, Term::Tuple(items) if !items.is_empty() && items[0] == Term::atom("__struct__"));
    let mut assocs = assocs.to_vec();
    if let Some(index) = assocs.iter().position(is_struct_key) {
        let message = "key :__struct__ is ignored when using structs".to_owned();
        file_warn_in_file(meta, e, Reason::IgnoredStructKeyInStruct, message);
        assocs.remove(index);
    }
    assocs
}

/// `assert_and_trace_struct_assocs/4`: a struct's keys are atoms. Elixir
/// logs each that is not and goes on.
fn assert_struct_keys(meta: &Term, assocs: &[Term], e: &Env) -> Expanded<()> {
    for assoc in assocs {
        if let Term::Tuple(pair) = assoc
            && pair.len() == 2
            && !matches!(pair[0], Term::Atom(_))
        {
            // Elixir's format gives no value after "got: ".
            let message = quoted::to_string(&pair[0]).map(|key| {
                format!("invalid key {key} for struct, struct keys must be atoms, got: ")
            });
            function_error(meta, e, worded("invalid_key_for_struct", message))?;
        }
    }
    Ok(())
}

/// `validate_kv/4`: every argument a pair; in a pattern, no key an
/// unpinned variable and no literal key twice. Outside a pattern Elixir
/// only warns of a repeated key.
fn validate_kv(meta: &Term, pairs: &[Term], original: &[Term], e: &Env) -> Expanded<()> {
    let mut used = BTreeSet::new();
    for (index, pair) in pairs.iter().enumerate() {
        let not_pair = || {
            let given = original.get(index)?;
            quoted::to_string(given)
                .map(|given| format!("expected key-value pairs in a map, got: {given}"))
        };
        let Term::Tuple(items) = pair else {
            return file_error(meta, worded("not_kv_pair", not_pair()));
        };
        let [key, _] = items.as_slice() else {
            return file_error(meta, worded("not_kv_pair", not_pair()));
        };
        if e.context == Context::Match {
            validate_match_key(meta, key)?;
        }
        // Literal keys compare as Erlang terms. Integer and float
        // keys are distinct, and a repeated variable is not a literal.
        if is_literal(key) && !used.insert(exnative_syntax::etf::encode(key)) {
            let message =
                quoted::to_string(key).map(|key| format!("key {key} will be overridden in map"));
            // Both diagnostics have file coordinates without a function site.
            if e.context == Context::Match {
                return file_error(meta, worded("repeated_key", message));
            }
            match message {
                Some(message) => file_warn_in_file(meta, e, Reason::RepeatedKey, message),
                None => crate::warnings::unsupported(e, "cannot format a repeated map key"),
            }
        }
    }
    Ok(())
}

/// `validate_match_key/3`: a variable in a pattern's key must be pinned.
fn validate_match_key(meta: &Term, key: &Term) -> Expanded<()> {
    match key {
        Term::Tuple(items) if items.len() == 3 => match triple(key) {
            Some((Term::Atom(name), _, Term::Atom(_))) => {
                let message = format!(
                    "cannot use variable {name} as map key inside a pattern. Map keys in patterns can only be literals (such as atoms, strings, tuples, and the like) or an existing variable matched with the pin operator (such as ^some_var)"
                );
                file_error(meta, worded("invalid_variable_in_map_key_match", message))
            }
            Some((Term::Atom(name), _, args)) if name == "::" => match list(args) {
                Some([left, _]) => validate_match_key(meta, left),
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
                validate_match_key(meta, &items[0])?;
                validate_match_key(meta, &items[2])
            }
        },
        Term::Tuple(items) if items.len() == 2 => {
            validate_match_key(meta, &items[0])?;
            validate_match_key(meta, &items[1])
        }
        Term::List { items, .. } => items
            .iter()
            .try_for_each(|item| validate_match_key(meta, item)),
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
