// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_expand.erl and lib/elixir/src/elixir_aliases.erl.

//! The lexical directives `alias`, `require` and `import`, and their
//! multi-alias form `alias Base.{A, B}`: each changes the environment of
//! what comes after it, and expands to the module it names. In a module body or at a
//! file's top level Elixir writes a call that records the directive for
//! its unused warning instead, which no definition holds.

use exnative_syntax::term::Term;

use crate::dispatch;
use crate::expand::{Out, expand, expand_aliases};
use crate::imports::{self, Info};
use crate::kernel;
use crate::meta::{atom, get, list, triple};
use crate::scope::assert_no_match_or_guard_scope;
use crate::state::{Env, ExState};
use crate::{Expanded, file_error, raise, unsupported};

/// `expand/3` of `alias`, `require` and `import` with one or two
/// arguments, or with a multi-alias first.
pub fn expand_directive(
    kind: &str,
    meta: &Term,
    args: &[Term],
    s: ExState,
    e: Env,
) -> Expanded<Out> {
    if get(meta, "counter").is_some() {
        return unsupported(format!("a {kind} a macro wrote"));
    }
    if let Some((base, refs)) = args.first().and_then(multi_alias) {
        let opts = match &args[1..] {
            [] => Term::list(vec![]),
            [opts] => {
                // `lists:keymember/3` raises on options that are no list.
                let Some(items) = list(opts) else {
                    return raise("Elixir.ArgumentError");
                };
                if items.iter().any(|item| key_of(item) == Some("as")) {
                    return file_error(meta, "as_in_multi_alias_call");
                }
                opts.clone()
            }
            // Elixir's `case Rest` has no clause for more options.
            _ => return raise("Elixir.CaseClauseError"),
        };
        return expand_multi_alias_call(kind, meta, base, refs, &opts, s, e);
    }
    let (reference, opts) = match args {
        [reference] => (reference, Term::list(vec![])),
        [reference, opts] => (reference, opts.clone()),
        _ => return unsupported(format!("{kind} with {} arguments", args.len())),
    };
    match kind {
        "alias" => expand_alias(meta, reference, &opts, s, e),
        "require" => expand_require(meta, reference, &opts, s, e),
        _ => expand_import(meta, reference, &opts, s, e),
    }
}

/// `{{:., _, [base, :{}]}, _, refs}`: the base and the references.
fn multi_alias(first: &Term) -> Option<(&Term, &[Term])> {
    let (dot, _, refs) = triple(first)?;
    let (dot_name, _, dot_args) = triple(dot)?;
    match (atom(dot_name), list(dot_args)) {
        (Some("."), Some([base, brace])) if atom(brace) == Some("{}") => Some((base, list(refs)?)),
        _ => None,
    }
}

/// `expand_multi_alias_call/7`: each reference under the base, as a
/// directive of its own, and the list of what they expand to.
fn expand_multi_alias_call(
    kind: &str,
    meta: &Term,
    base: &Term,
    refs: &[Term],
    opts: &Term,
    s: ExState,
    e: Env,
) -> Expanded<Out> {
    let (base_ref, mut s, mut e) = expand_without_aliases_report(base, s, e)?;
    let Some(base_ref) = atom(&base_ref).map(str::to_owned) else {
        return file_error(meta, "invalid_alias");
    };
    let mut expanded = Vec::with_capacity(refs.len());
    for reference in refs {
        let module = match triple(reference) {
            Some((Term::Atom(name), _, parts)) if name == "__aliases__" => {
                let mut all = vec![Term::atom(&base_ref)];
                all.extend(list(parts).unwrap_or_default().iter().cloned());
                dispatch::concat(&all)?
            }
            _ => match reference {
                Term::Atom(name) => dispatch::concat(&[Term::atom(&base_ref), Term::atom(name)])?,
                _ => return file_error(meta, format!("expected_compile_time_module {kind}")),
            },
        };
        let args = [Term::atom(&module), opts.clone()];
        let (one, next_s, next_e) = expand_directive(kind, meta, &args, s, e)?;
        expanded.push(one);
        (s, e) = (next_s, next_e);
    }
    Ok((Term::list(expanded), s, e))
}

/// `expand/3` of `{alias, Meta, [Ref, Opts]}`.
fn expand_alias(meta: &Term, reference: &Term, opts: &Term, s: ExState, e: Env) -> Expanded<Out> {
    assert_no_match_or_guard_scope(meta, "alias", &s, &e)?;
    let (reference, s, e) = expand_without_aliases_report(reference, s, e)?;
    let (opts, s, e) = expand_opts(meta, "alias", &["as", "warn"], &no_alias_opts(opts)?, s, e)?;
    let Some(module) = atom(&reference).map(str::to_owned) else {
        return file_error(meta, "expected_compile_time_module alias");
    };
    let e = alias(meta, &module, true, list(&opts).unwrap_or_default(), e)?;
    Ok((Term::atom(&module), s, e))
}

/// `expand/3` of `{require, Meta, [Ref, Opts]}`.
fn expand_require(meta: &Term, reference: &Term, opts: &Term, s: ExState, e: Env) -> Expanded<Out> {
    assert_no_match_or_guard_scope(meta, "require", &s, &e)?;
    let (reference, s, e) = expand_without_aliases_report(reference, s, e)?;
    let (opts, s, mut e) = expand_opts(
        meta,
        "require",
        &["as", "warn"],
        &no_alias_opts(opts)?,
        s,
        e,
    )?;
    if get(meta, "defined").is_some() {
        return unsupported("a require that defmodule wrote for a nested module");
    }
    let Some(module) = atom(&reference).map(str::to_owned) else {
        return file_error(meta, "expected_compile_time_module require");
    };
    ensure_loaded(meta, &module, &e)?;
    // `elixir_aliases:require/5`: an ordered set.
    if let Err(at) = e.requires.binary_search(&module) {
        e.requires.insert(at, module.clone());
    }
    let e = alias(meta, &module, false, list(&opts).unwrap_or_default(), e)?;
    Ok((Term::atom(&module), s, e))
}

/// `expand/3` of `{import, Meta, [Ref, Opts]}`.
fn expand_import(meta: &Term, reference: &Term, opts: &Term, s: ExState, e: Env) -> Expanded<Out> {
    assert_no_match_or_guard_scope(meta, "import", &s, &e)?;
    let (reference, s, e) = expand_without_aliases_report(reference, s, e)?;
    let (opts, s, e) = expand_opts(meta, "import", &["only", "except", "warn"], opts, s, e)?;
    let Some(module) = atom(&reference).map(str::to_owned) else {
        return file_error(meta, "expected_compile_time_module import");
    };
    ensure_loaded(meta, &module, &e)?;
    let info = match (kernel::exports(&module), e.loaded.get(&module)) {
        (Some((functions, macros)), _) => Info {
            functions: functions
                .iter()
                .map(|&(name, arity)| (name.to_owned(), arity))
                .collect(),
            macros: macros
                .iter()
                .map(|&(name, arity)| (name.to_owned(), arity))
                .collect(),
        },
        (None, Some(Some(exports))) => Info {
            functions: exports.to_vec(),
            macros: Vec::new(),
        },
        _ => {
            return unsupported(format!(
                "an import of {module}, whose functions and macros the expander does not know"
            ));
        }
    };
    let e = imports::import(meta, &module, list(&opts).unwrap_or_default(), &info, e)?;
    Ok((Term::atom(&module), s, e))
}

/// `expand_without_aliases_report/3`.
fn expand_without_aliases_report(reference: &Term, s: ExState, e: Env) -> Expanded<Out> {
    match triple(reference) {
        Some((Term::Atom(name), meta, parts)) if name == "__aliases__" => {
            expand_aliases(meta, list(parts).unwrap_or_default(), s, e)
        }
        _ => expand(reference, s, e),
    }
}

/// `no_alias_opts/1`: an `as:` alias of atoms joined, not expanded.
fn no_alias_opts(opts: &Term) -> Expanded<Term> {
    let Some(items) = list(opts) else {
        return Ok(opts.clone());
    };
    let Some(at) = items.iter().position(|item| key_of(item) == Some("as")) else {
        return Ok(opts.clone());
    };
    let Term::Tuple(pair) = &items[at] else {
        return Ok(opts.clone());
    };
    let joined = match triple(&pair[1]) {
        Some((Term::Atom(name), _, parts)) if name == "__aliases__" => match list(parts) {
            Some(parts @ [Term::Atom(_), ..]) => Term::atom(&dispatch::concat(parts)?),
            _ => pair[1].clone(),
        },
        _ => pair[1].clone(),
    };
    let mut items = items.to_vec();
    items[at] = Term::Tuple(vec![Term::atom("as"), joined]);
    Ok(Term::list(items))
}

/// `expand_opts/6`: the options expanded, then checked.
fn expand_opts(
    meta: &Term,
    kind: &str,
    allowed: &[&str],
    opts: &Term,
    s: ExState,
    e: Env,
) -> Expanded<Out> {
    let (opts, s, e) = expand(opts, s, e)?;
    let Some(items) = list(&opts) else {
        return file_error(meta, format!("options_are_not_keyword {kind}"));
    };
    for item in items {
        if let Term::Tuple(pair) = item
            && pair.len() == 2
            && !atom(&pair[0]).is_some_and(|key| allowed.contains(&key))
        {
            return file_error(meta, format!("unsupported_option {kind}"));
        }
    }
    Ok((opts, s, e))
}

/// The key of a `{key, value}` pair whose key is an atom.
fn key_of(item: &Term) -> Option<&str> {
    match item {
        Term::Tuple(pair) if pair.len() == 2 => atom(&pair[0]),
        _ => None,
    }
}

/// `elixir_aliases:alias/6`: the environment with the alias `as:` names,
/// or the one Elixir infers when `include_by_default`.
fn alias(
    meta: &Term,
    module: &str,
    include_by_default: bool,
    opts: &[Term],
    mut e: Env,
) -> Expanded<Env> {
    let as_value = opts.iter().find_map(|item| match item {
        Term::Tuple(pair) if pair.len() == 2 && atom(&pair[0]) == Some("as") => Some(&pair[1]),
        _ => None,
    });
    let new = match as_value {
        Some(Term::Atom(name)) if name != "true" && name != "false" => {
            match name.strip_prefix("Elixir.") {
                Some(rest) if rest.starts_with(|c: char| c.is_ascii_uppercase()) => {
                    if rest.split('.').filter(|part| !part.is_empty()).count() != 1 {
                        return file_error(meta, "invalid_alias_for_as nested_alias");
                    }
                    name.clone()
                }
                _ => return file_error(meta, "invalid_alias_for_as not_alias"),
            }
        }
        Some(_) => return file_error(meta, "invalid_alias_for_as not_alias"),
        None if include_by_default => match module.strip_prefix("Elixir.") {
            Some(rest) if rest.starts_with(|c: char| c.is_ascii_uppercase()) => {
                format!("Elixir.{}", rest.rsplit('.').next().unwrap_or(rest))
            }
            _ => return file_error(meta, "invalid_alias_module"),
        },
        None => return Ok(e),
    };
    if new == module {
        e.aliases.retain(|(key, _)| *key != new);
    } else if let Some(entry) = e.aliases.iter_mut().find(|(key, _)| *key == new) {
        entry.1 = module.to_owned();
    } else {
        e.aliases.push((new, module.to_owned()));
    }
    Ok(e)
}

/// `elixir_aliases:ensure_loaded/3`, for the modules the expander can tell
/// are loaded or not: Kernel and the others of Elixir's it has tables of,
/// the modules the file compiled before this one, and those the top level
/// defines, which are not loaded while it expands.
fn ensure_loaded(meta: &Term, module: &str, e: &Env) -> Expanded<()> {
    if module == "Elixir.Kernel" {
        return Ok(());
    }
    if e.module.as_deref() == Some(module) {
        return file_error(meta, format!("circular_module {module}"));
    }
    if e.loaded.contains_key(module) || kernel::exports(module).is_some() {
        return Ok(());
    }
    if e.context_modules.iter().any(|defined| defined == module) {
        return file_error(meta, format!("scheduled_module {module}"));
    }
    unsupported(format!(
        "a require of {module}, which the expander cannot tell is loaded"
    ))
}
