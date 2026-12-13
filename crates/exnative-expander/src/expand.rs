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

use crate::dispatch::{self, Alias, Import};
use crate::meta::{self, atom, is_literal, list, triple};
use crate::rewrite;
use crate::scope::{assert_no_guard_scope, assert_no_match_or_guard_scope, assert_no_match_scope};
use crate::state::{Context, Env, ExState, Prematch};
use crate::{Expanded, file_error, function_error, module_error, unsupported};
use crate::{bitstrings, branches, captures, clauses, comprehensions, maps};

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
        _ => file_error(meta, "invalid_call"),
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
        ("->", Some([_, _])) => file_error(meta, "unhandled_arrow_op"),
        ("::", Some([_, _])) => file_error(meta, "unhandled_type_op"),
        ("|", Some([_, _])) => file_error(meta, "unhandled_cons_op"),
        ("__block__", Some(items)) => expand_block(meta, items, s, e),
        ("__aliases__", Some(parts)) => expand_aliases(meta, parts, s, e),
        ("alias" | "require" | "import", Some(items))
            if !items.is_empty() && (items.len() <= 2 || is_multi_alias(&items[0])) =>
        {
            unsupported(name.to_owned())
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
                function_error(meta, &e, "stacktrace_not_allowed")?;
            }
            Ok((
                Term::call(Term::atom(name), meta.clone(), args.clone()),
                s,
                e,
            ))
        }
        ("__CALLER__" | "__ENV__", None) if context => unsupported(name.to_owned()),
        ("__cursor__", Some(_)) => file_error(meta, "__cursor__"),
        ("unquote" | "unquote_splicing", Some([_])) => {
            file_error(meta, format!("unquote_outside_quote {name}"))
        }
        ("quote", Some(items)) if items.len() == 1 || items.len() == 2 => unsupported("quote"),
        ("&", Some([arg])) => captures::expand_capture(meta, arg, s, e),
        ("fn", Some(_)) => branches::expand_fn(meta, args, s, e),
        ("cond", Some([opts])) => branches::expand_cond(meta, opts, s, e),
        ("receive", Some([opts])) => branches::expand_receive(meta, opts, s, e),
        ("case", Some([expr, opts])) => branches::expand_case(meta, expr, opts, s, e),
        ("try", Some([opts])) => branches::expand_try(meta, opts, s, e),
        ("for", Some(items)) if !items.is_empty() => {
            comprehensions::expand_for(meta, items, true, s, e)
        }
        ("with", Some(items)) if !items.is_empty() => unsupported("with"),
        ("super", Some(_)) => unsupported("super"),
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
                let (item, next_s, next_e) = match statement {
                    Some((for_meta, args)) => {
                        comprehensions::expand_for(for_meta, args, false, s, e)?
                    }
                    None => expand(item, s, e)?,
                };
                expanded.push(item);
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

/// `expand_aliases/4`: the module an alias names.
fn expand_aliases(meta: &Term, parts: &[Term], s: ExState, e: Env) -> Expanded<Out> {
    match dispatch::expand_or_concat(meta, parts)? {
        Alias::Module(module) => Ok((Term::atom(&module), s, e)),
        Alias::Concat(head, tail) => {
            let (head, s, e) = expand(&head, s, e)?;
            if atom(&head).is_none() {
                return file_error(meta, "invalid_alias");
            }
            let mut all = vec![head];
            all.extend(tail);
            let module = dispatch::concat(&all)?;
            Ok((Term::atom(&module), s, e))
        }
    }
}

/// `^var`: the variable as it was before the match. Elixir logs a pin
/// outside a match, or of anything but a variable, and goes on with the
/// pin as written.
fn expand_pin(meta: &Term, arg: &Term, s: ExState, e: Env) -> Expanded<Out> {
    let as_written = || Term::call(Term::atom("^"), meta.clone(), Term::list(vec![arg.clone()]));
    let (Prematch::Match { read, .. } | Prematch::Bitsize { read, .. }) = &s.prematch else {
        function_error(meta, &e, "pin_outside_of_match")?;
        return Ok((as_written(), s, e));
    };
    let pinned = ExState {
        prematch: Prematch::Pin,
        read: read.clone(),
        ..s.clone()
    };
    let (var, _, _) = expand(arg, pinned, e.clone().with_context(Context::None))?;
    match triple(&var) {
        Some((Term::Atom(_), _, Term::Atom(_))) => Ok((
            Term::call(Term::atom("^"), meta.clone(), Term::list(vec![var])),
            s,
            e,
        )),
        _ => {
            function_error(meta, &e, "invalid_arg_for_pin")?;
            Ok((as_written(), s, e))
        }
    }
}

/// `_`, which only a pattern may hold, with a version of its own; Elixir
/// logs one anywhere else and goes on with it.
fn expand_underscore(meta: &Term, kind: &Term, mut s: ExState, e: Env) -> Expanded<Out> {
    if e.context != Context::Match {
        function_error(meta, &e, "unbound_underscore")?;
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
fn expand_var(name: &str, meta: &Term, kind: &Term, mut s: ExState, e: Env) -> Expanded<Out> {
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
            Some(&version) if version >= prematch_version => version,
            _ => {
                let version = s.version;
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
        // knew before the match (`unpinned_bitsize_var`).
        if let Prematch::Bitsize { read, original } = &s.prematch
            && !read.contains_key(&var)
            && original.contains_key(&var)
        {
            function_error(meta, &e, format!("undefined_var {name}"))?;
            return Ok((unversioned(), s, e));
        }
        return Ok((versioned(version), s, e));
    }
    if e.context == Context::Guard {
        function_error(meta, &e, format!("undefined_var {name}"))?;
        return Ok((unversioned(), s, e));
    }
    if s.prematch == Prematch::Pin {
        function_error(meta, &e, format!("undefined_var_pin {name}"))?;
        return Ok((unversioned(), s, e));
    }
    if meta::get(meta, "if_undefined").and_then(atom) == Some("apply") {
        return expand_local_call(name, meta, &[], s, e);
    }
    function_error(meta, &e, format!("undefined_var {name}"))?;
    Ok((unversioned(), s, e))
}

/// A local call: to an imported function, as a remote call, or to a
/// function of the module.
fn expand_local_call(name: &str, meta: &Term, args: &[Term], s: ExState, e: Env) -> Expanded<Out> {
    if args.len() == 1
        && let Some(kind) = meta::get(meta, "ambiguous_op")
        && s.read
            .contains_key(&(name.to_owned(), exnative_syntax::diff::elixir_like(kind)))
    {
        return file_error(meta, format!("op_ambiguity {name}"));
    }
    match dispatch::dispatch_import(meta, name, args.len(), &e)? {
        Import::Function { receiver, name } => {
            let sl = s.clone().prepare_write(&e);
            expand_remote(&Term::atom(&receiver), meta, &name, meta, args, s, sl, e)
        }
        Import::Local => {
            if e.function.is_none() {
                return file_error(meta, format!("undefined_function {name}/{}", args.len()));
            }
            // `expand_local/5` logs a local call in a pattern or a guard,
            // and expands on.
            if e.context != Context::None {
                module_error(
                    meta,
                    &e,
                    format!("invalid_local_invocation {name}/{}", args.len()),
                )?;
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
fn expand_dot_call(dot: &Term, meta: &Term, args: &[Term], s: ExState, e: Env) -> Expanded<Out> {
    let Some((Term::Atom(dot_name), dot_meta, dot_args)) = triple(dot) else {
        return file_error(meta, "invalid_call");
    };
    if dot_name != "." {
        return file_error(meta, "invalid_call");
    }
    match list(dot_args) {
        Some([left, Term::Atom(right)]) if matches!(left, Term::Tuple(_) | Term::Atom(_)) => {
            if triple(left).is_some_and(|(name, _, kind)| {
                atom(name) == Some("__ENV__") && atom(kind).is_some()
            }) {
                return unsupported("__ENV__");
            }
            let sl = s.clone().prepare_write(&e);
            let (left, sl, el) = expand(left, sl, e)?;
            match atom(&left) {
                Some(receiver) => {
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
        _ => file_error(meta, "invalid_call"),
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
        return file_error(meta, "invalid_call");
    }
    match e.context {
        Context::Guard if matches!(receiver, Term::Tuple(_)) => {
            // Elixir logs `map.field()` in a guard and goes on with it as
            // the field's read.
            if !meta::is_true(meta, "no_parens") {
                function_error(meta, &e, "parens_map_lookup")?;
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
                Context::Match if atom(receiver) == Some("erlang") && right == "++" => {
                    unsupported("++ in a match")
                }
                Context::Match => file_error(meta, "invalid_match"),
                _ => Ok((
                    rewrite::guard(receiver, dot_meta, right, meta, args)?,
                    sa,
                    ea,
                )),
            }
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
fn mapfold_expand(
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
fn expand_args_from(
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
