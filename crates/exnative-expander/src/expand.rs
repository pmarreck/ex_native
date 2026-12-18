// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_expand.erl.

//! The expansion of a quoted expression, as `elixir_expand:expand/3`: each
//! form is expanded with the expansion state and the environment, and
//! returns its expansion with both as they are after it.

use exnative_syntax::term::Term;

use crate::calls::{expand_dot_call, expand_local_call, invalid_call};
use crate::dispatch::{self, Alias};
use crate::lexical;
use crate::meta::{atom, is_literal, list, triple};
use crate::quote;
use crate::quoted;
use crate::scope::{assert_no_guard_scope, assert_no_match_scope};
use crate::state::{Context, Env, ExState};
use crate::variables::{expand_pin, expand_underscore, expand_var};
use crate::warnings::{Reason, file_warn, file_warn_worded};
use crate::{Expanded, file_error, function_error, unsupported, worded};
use crate::{bitstrings, branches, captures, clauses, comprehensions, directives, maps, with};

/// An expansion with the state and environment after it.
pub type Out = (Term, ExState, Env);

/// `elixir_expand:expand/3`.
pub fn expand(ast: &Term, s: ExState, e: Env) -> Expanded<Out> {
    match ast {
        Term::Tuple(items) if items.len() == 3 => {
            expand_triple(&items[0], &items[1], &items[2], s, e)
        }
        Term::Tuple(items) if items.len() == 2 => {
            let (args, s, e) = expand_args(items, s, e)?;
            Ok((Term::Tuple(args), s, e))
        }
        Term::List { items, tail: None } => expand_list_literal(items, s, e),
        // `0.0` in a pattern, which Elixir warns matches only `+0.0`.
        Term::Float(zero) if *zero == 0.0 && e.context == Context::Match => {
            let message = "pattern matching on 0.0 is equivalent to matching only on +0.0. Instead you must match on +0.0 or -0.0";
            file_warn(
                &nowhere(),
                &e,
                Reason::InvalidMatchOnZeroFloat,
                message.to_owned(),
            );
            Ok((ast.clone(), s, e))
        }
        Term::Atom(_) | Term::Integer(_) | Term::Float(_) | Term::Binary(_) => {
            Ok((ast.clone(), s, e))
        }
        Term::List { .. } => unsupported("an improper list in quoted code"),
        _ => file_error(&nowhere(), "invalid_quoted_expr"),
    }
}

/// The metadata of an error Elixir places at no line, `[{line, 0}]`.
fn nowhere() -> Term {
    Term::list(vec![])
}

fn expand_triple(name: &Term, meta: &Term, args: &Term, s: ExState, e: Env) -> Expanded<Out> {
    if list(meta).is_none() {
        return unsupported("a form whose metadata is not a list");
    }
    match name {
        Term::Atom(name) => expand_named(name, meta, args, s, e),
        Term::Tuple(_) => match list(args) {
            Some(args) => expand_dot_call(name, meta, args, s, e),
            None => file_error(&nowhere(), "invalid_quoted_expr"),
        },
        _ => file_error(
            meta,
            worded(
                "invalid_call",
                invalid_call(&Term::call(name.clone(), meta.clone(), args.clone())),
            ),
        ),
    }
}

fn expand_named(name: &str, meta: &Term, args: &Term, s: ExState, e: Env) -> Expanded<Out> {
    let form =
        |name: &str, args: Vec<Term>| Term::call(Term::atom(name), meta.clone(), Term::list(args));
    let context = atom(args).is_some();
    match (name, list(args)) {
        ("=", Some([left, right])) => expand_match_operator(meta, left, right, s, e),
        ("{}", Some(items)) => {
            let (items, s, e) = expand_args(items, s, e)?;
            Ok((form("{}", items), s, e))
        }
        ("%{}", Some(items)) => maps::expand_map(meta, items, s, e),
        ("%", Some([left, right])) => maps::expand_struct(meta, left, right, s, e),
        ("<<>>", Some(items)) => bitstrings::expand_bitstring(meta, items, false, s, e),
        ("->", Some([_, _])) => file_error(
            meta,
            worded(
                "unhandled_arrow_op",
                "misplaced operator ->\n\nThis typically means invalid syntax or a macro is not available in scope".to_owned(),
            ),
        ),
        ("::", Some([_, _])) => file_error(
            meta,
            worded(
                "unhandled_type_op",
                "misplaced operator ::/2\n\nThe :: operator is typically used in bitstrings to specify types and sizes of segments:\n\n    <<size::32-integer, letter::utf8, rest::binary>>\n\nIt is also used in typespecs, such as @type and @spec, to describe inputs and outputs".to_owned(),
            ),
        ),
        ("|", Some([_, _])) => file_error(
            meta,
            worded(
                "unhandled_cons_op",
                "misplaced operator |/2\n\nThe | operator is typically used between brackets to mark the tail of a list:\n\n    [head | tail]\n    [head, middle, ... | tail]\n\nIt is also used to update maps and structs, via the %{map | key: value} notation, and in typespecs, such as @type and @spec, to express the union of two types".to_owned(),
            ),
        ),
        ("__block__", Some(items)) => expand_block(meta, items, s, e),
        ("__aliases__", Some(parts)) => expand_aliases(meta, parts, true, s, e),
        ("alias" | "require" | "import", Some(items))
            if !items.is_empty() && (items.len() <= 2 || is_multi_alias(&items[0])) =>
        {
            directives::expand_directive(name, meta, items, s, e)
        }
        ("__MODULE__", None) if context => {
            let module = e
                .module
                .as_deref()
                .map_or_else(|| Term::atom("nil"), Term::atom);
            Ok((module, s, e))
        }
        ("__DIR__", None) if context => Ok((Term::binary(&dirname(&e.file)), s, e)),
        ("__STACKTRACE__", None) if context => {
            assert_no_match_scope(meta, "__STACKTRACE__", &e)?;
            if !s.stacktrace {
                let message = "__STACKTRACE__ is available only inside catch and rescue clauses of try expressions";
                function_error(meta, &e, worded("stacktrace_not_allowed", message.to_owned()))?;
            }
            Ok((
                Term::call(Term::atom(name), meta.clone(), args.clone()),
                s,
                e,
            ))
        }
        // In a macro's clause, `__CALLER__` stays as it is, for the
        // evaluator to give the caller's environment where it runs.
        ("__CALLER__", None) if context && s.caller && e.context != Context::Match => Ok((
            Term::call(Term::atom(name), meta.clone(), args.clone()),
            s,
            e,
        )),
        ("__ENV__", None) if context => Ok((crate::environment::quoted(meta, &s, &e)?, s, e)),
        ("__CALLER__", None) if context => unsupported(name.to_owned()),
        ("__cursor__", Some(_)) => file_error(
            meta,
            worded(
                "__cursor__",
                "reserved special form __cursor__ cannot be expanded, it is used exclusively to annotate ASTs".to_owned(),
            ),
        ),
        ("unquote" | "unquote_splicing", Some([_])) => {
            file_error(meta, worded("unquote_outside_quote", format!("{name} called outside quote")))
        }
        ("quote", Some(items)) if items.len() == 1 || items.len() == 2 => {
            quote::expand_quote(meta, items, s, e)
        }
        ("&", Some([arg])) => captures::expand_capture(meta, arg, s, e),
        ("fn", Some(_)) => branches::expand_fn(meta, args, s, e),
        ("cond", Some([opts])) => branches::expand_cond(meta, opts, s, e),
        ("receive", Some([opts])) => branches::expand_receive(meta, opts, s, e),
        ("case", Some([expr, opts])) => branches::expand_case(meta, expr, opts, s, e),
        ("try", Some([opts])) => branches::expand_try(meta, opts, s, e),
        ("for", Some(items)) if !items.is_empty() => {
            comprehensions::expand_for(meta, items, true, s, e)
        }
        ("with", Some(items)) if !items.is_empty() => with::expand_with(meta, items, s, e),
        ("super", Some(items)) => crate::definitions::overridable::call(meta, items, s, e),
        ("^", Some([arg])) => expand_pin(meta, arg, s, e),
        ("_", None) if context => expand_underscore(meta, args, s, e),
        (_, None) if context => expand_var(name, meta, args, s, e),
        (".", Some(_)) => unsupported("a dot outside a call"),
        (_, Some(items)) => expand_local_call(name, meta, items, s, e),
        _ => file_error(&nowhere(), "invalid_quoted_expr"),
    }
}

/// `{Kind, Meta, [{{'.', _, [Base, '{}']}, _, Refs} | Rest]}`, as
/// `alias Base.{A, B}` is written.
fn is_multi_alias(first: &Term) -> bool {
    triple(first)
        .and_then(|(dot, _, _)| triple(dot))
        .is_some_and(|(dot, _, dot_args)| {
            atom(dot) == Some(".")
                && list(dot_args)
                    .is_some_and(|items| items.len() == 2 && atom(&items[1]) == Some("{}"))
        })
}

/// `filename:dirname/1` of a file path.
fn dirname(file: &str) -> String {
    match file.rfind('/') {
        None => ".".to_owned(),
        Some(0) => "/".to_owned(),
        Some(at) => file[..at].to_owned(),
    }
}

/// `=` outside a match: the right side, then the left side as a pattern.
fn expand_match_operator(
    meta: &Term,
    left: &Term,
    right: &Term,
    s: ExState,
    e: Env,
) -> Expanded<Out> {
    assert_no_guard_scope(meta, "=", &s, &e)?;
    match e.context {
        Context::Match => {
            let node = Term::call(
                Term::atom("="),
                meta.clone(),
                Term::list(vec![left.clone(), right.clone()]),
            );
            clauses::parallel_match(meta, &node, s, e)
        }
        Context::Guard | Context::None => {
            let before = s.clone();
            let (right, sr, er) = expand(right, s, e)?;
            let (left, sl, el) = clauses::match_pattern(meta, left, sr, &before, er)?;
            let node = Term::call(Term::atom("="), meta.clone(), Term::list(vec![left, right]));
            Ok((node, sl, el))
        }
    }
}

/// `__block__`: nothing is `nil`, one form is that form.
fn expand_block(meta: &Term, items: &[Term], mut s: ExState, mut e: Env) -> Expanded<Out> {
    match items {
        [] => Ok((Term::atom("nil"), s, e)),
        [only] => expand(only, s, e),
        _ => {
            let mut expanded = Vec::with_capacity(items.len());
            let last = items.len() - 1;
            for (index, item) in items.iter().enumerate() {
                // A comprehension before the block's end is a statement:
                // its value, even as `_ = for ...`, is not collected.
                let statement = if index == last {
                    None
                } else {
                    statement_for(item)
                };
                let (expanded_item, next_s, next_e) = match statement {
                    Some((for_meta, args)) => {
                        comprehensions::expand_for(for_meta, args, false, s, e)?
                    }
                    None => {
                        let out = expand(item, s, e)?;
                        if index != last {
                            warn_useless(meta, item, &out.0, &out.2);
                        }
                        out
                    }
                };
                expanded.push(expanded_item);
                (s, e) = (next_s, next_e);
            }
            Ok((
                Term::call(Term::atom("__block__"), meta.clone(), Term::list(expanded)),
                s,
                e,
            ))
        }
    }
}

/// `is_useless_building/3`, judged on the code before its expansion: a
/// number or string, a module attribute's read, or a variable that
/// expanded to itself, before the end of a block, whose value nothing uses.
fn warn_useless(block_meta: &Term, item: &Term, expanded: &Term, e: &Env) {
    match item {
        Term::Binary(_) | Term::Integer(_) | Term::Float(_) => {
            let message = quoted::to_string(item).map(|literal| {
                format!("code block contains unused literal {literal} (remove the literal or assign it to _ to avoid warnings)")
            });
            file_warn_worded(block_meta, e, Reason::UselessLiteral, message);
        }
        _ => {
            if let Some((Term::Atom(at), at_meta, args)) = triple(item)
                && at == "@"
                && let Some([attribute]) = list(args)
                && let Some((Term::Atom(name), _, context)) = triple(attribute)
                && (matches!(context, Term::Atom(_))
                    || list(context).is_some_and(<[Term]>::is_empty))
            {
                let message = format!(
                    "module attribute @{name} in code block has no effect as it is never returned (remove the attribute or assign it to _ to avoid warnings)"
                );
                file_warn(at_meta, e, Reason::UselessAttr, message);
                return;
            }
            if let Some((Term::Atom(name), var_meta, context @ Term::Atom(_))) = triple(item)
                && let Some((Term::Atom(expanded_name), _, expanded_context)) = triple(expanded)
                && expanded_name == name
                && expanded_context == context
            {
                let message = format!(
                    "variable {name} in code block has no effect as it is never returned (remove the variable or assign it to _ to avoid warnings)"
                );
                file_warn(var_meta, e, Reason::UselessVar, message);
            }
        }
    }
}

/// The comprehension `expand_block/5` expands as a statement: `for ...`,
/// or `_ = for ...`, whose match it drops.
fn statement_for(item: &Term) -> Option<(&Term, &[Term])> {
    fn comprehension(term: &Term) -> Option<(&Term, &[Term])> {
        match triple(term) {
            Some((Term::Atom(name), meta, args)) if name == "for" => list(args)
                .filter(|args| !args.is_empty())
                .map(|args| (meta, args)),
            _ => None,
        }
    }
    if let Some(found) = comprehension(item) {
        return Some(found);
    }
    match triple(item) {
        Some((Term::Atom(name), _, args)) if name == "=" => match list(args) {
            Some([underscore, right]) if matches!(triple(underscore), Some((Term::Atom(u), _, Term::Atom(_))) if u == "_") => {
                comprehension(right)
            }
            _ => None,
        },
        _ => None,
    }
}

/// `expand_aliases/4`: the module an alias names, reported as a reference
/// to it (`alias_reference`) unless a directive names it.
pub(crate) fn expand_aliases(
    meta: &Term,
    parts: &[Term],
    report: bool,
    s: ExState,
    e: Env,
) -> Expanded<Out> {
    match dispatch::expand_or_concat(meta, parts, &e)? {
        Alias::Module(module) => {
            if let Some(name) = module
                .strip_prefix("Elixir.")
                .filter(|name| matches!(*name, "True" | "False" | "Nil"))
            {
                let message = format!(
                    "reserved alias \"{name}\" expands to the atom :\"Elixir.{name}\". Perhaps you meant to write \"{}\" instead?",
                    name.to_lowercase()
                );
                file_warn(meta, &e, Reason::CommonlyMistakenAlias, message);
            }
            if report {
                lexical::source_alias(meta, &module, &e);
            }
            Ok((Term::atom(&module), s, e))
        }
        Alias::Concat(head, tail) => {
            let (head, s, e) = expand(&head, s, e)?;
            if atom(&head).is_none() {
                let alias = Term::call(
                    Term::atom("__aliases__"),
                    meta.clone(),
                    Term::list(parts.to_vec()),
                );
                let message = quoted::to_string(&alias).map(|alias| {
                    format!(
                        "invalid alias: \"{alias}\". If you wanted to define an alias, an alias must expand to an atom at compile time but it did not, you may use Module.concat/2 to build it at runtime. If instead you wanted to invoke a function or access a field, wrap the function or field name in double quotes"
                    )
                });
                return file_error(meta, worded("invalid_alias", message));
            }
            let mut all = vec![head];
            all.extend(tail);
            let module = dispatch::concat(&all)?;
            if report {
                lexical::source_alias(meta, &module, &e);
            }
            Ok((Term::atom(&module), s, e))
        }
    }
}

/// `elixir_expand:expand_args/3`: arguments, whose variables one argument
/// defines are not readable by the next outside a match.
pub fn expand_args(args: &[Term], s: ExState, e: Env) -> Expanded<(Vec<Term>, ExState, Env)> {
    if let [arg] = args {
        let (arg, s, e) = expand(arg, s, e)?;
        return Ok((vec![arg], s, e));
    }
    if e.context == Context::Match {
        return mapfold_expand(args, s, e);
    }
    let prepared = s.clone().prepare_write_always();
    let (args, sa, ea) = expand_args_from(args, prepared, &s, e)?;
    Ok((args, sa.close_write(&s), ea))
}

/// `mapfold(fun expand/3, ...)`.
pub(crate) fn mapfold_expand(
    args: &[Term],
    mut s: ExState,
    mut e: Env,
) -> Expanded<(Vec<Term>, ExState, Env)> {
    let mut expanded = Vec::with_capacity(args.len());
    for arg in args {
        let (arg, next_s, next_e) = expand(arg, s, e)?;
        expanded.push(arg);
        (s, e) = (next_s, next_e);
    }
    Ok((expanded, s, e))
}

/// `mapfold(fun expand_arg/3, {Acc, S}, ...)`: each argument expanded with
/// `upper`'s reads and the writes so far; a literal passes through.
pub(crate) fn expand_args_from(
    args: &[Term],
    mut acc: ExState,
    upper: &ExState,
    mut e: Env,
) -> Expanded<(Vec<Term>, ExState, Env)> {
    let mut expanded = Vec::with_capacity(args.len());
    for arg in args {
        if is_literal(arg) {
            expanded.push(arg.clone());
            continue;
        }
        let (arg, next_acc, next_e) = expand(arg, acc.reset_read(upper), e)?;
        expanded.push(arg);
        (acc, e) = (next_acc, next_e);
    }
    Ok((expanded, acc, e))
}

/// A list: in a match, expanded in order; elsewhere, like arguments. A
/// last element `{:|, meta, [head, tail]}` is the list's tail.
fn expand_list_literal(items: &[Term], s: ExState, e: Env) -> Expanded<Out> {
    let (last_cons, plain) = match items.split_last() {
        Some((last, rest)) => match triple(last) {
            Some((Term::Atom(name), cons_meta, cons_args))
                if name == "|" && list(cons_args).is_some_and(|a| a.len() == 2) =>
            {
                (Some((cons_meta, list(cons_args).unwrap_or_default())), rest)
            }
            _ => (None, items),
        },
        None => (None, items),
    };
    let finish = |mut expanded: Vec<Term>, cons: Option<(&Term, Vec<Term>)>| {
        if let Some((cons_meta, pair)) = cons {
            expanded.push(Term::call(
                Term::atom("|"),
                cons_meta.clone(),
                Term::list(pair),
            ));
        }
        Term::list(expanded)
    };
    if e.context == Context::Match {
        let (expanded, s, e) = mapfold_expand(plain, s, e)?;
        return match last_cons {
            Some((cons_meta, pair)) => {
                let (pair, s, e) = mapfold_expand(pair, s, e)?;
                Ok((finish(expanded, Some((cons_meta, pair))), s, e))
            }
            None => Ok((finish(expanded, None), s, e)),
        };
    }
    let prepared = s.clone().prepare_write_always();
    let (expanded, acc, e) = expand_args_from(plain, prepared, &s, e)?;
    let (cons, acc, e) = match last_cons {
        Some((cons_meta, pair)) => {
            let (pair, acc, e) = expand_args_from(pair, acc, &s, e)?;
            (Some((cons_meta, pair)), acc, e)
        }
        None => (None, acc, e),
    };
    Ok((finish(expanded, cons), acc.close_write(&s), e))
}
