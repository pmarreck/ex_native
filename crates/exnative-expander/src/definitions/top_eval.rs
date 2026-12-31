//! Top-level compile-time bindings (`=`), comprehensions (`for`), and
//! `unquote/1` substitution for declarations generated outside a module.

use std::cell::RefCell;
use std::rc::Rc;

use exnative_eval::Value;
use exnative_syntax::term::Term;

use super::Rejection;
use crate::attributes;
use crate::expand::expand;
use crate::meta::{self, atom, list, triple};
use crate::state::{Env, ExState};
use crate::{Expanded, Stop, unsupported};

fn eval_env(top: &Env) -> Env {
    let mut env = top.clone();
    if env.module.is_none() {
        env.module = Some("Elixir.Kernel".to_owned());
    }
    env
}

/// Look up the latest atom-valued binding for `var` in `e.body_bindings`.
pub(super) fn lookup_atom(var: &str, e: &Env) -> Option<String> {
    e.body_eval
        .bindings
        .borrow()
        .iter()
        .rev()
        .find_map(|((name, _), value)| match value {
            Value::Atom(atom) if name == var => Some(atom.clone()),
            _ => None,
        })
}

/// Evaluate a top-level remote call (e.g. `Postgrex.Types.define(...)`),
/// returning any modules created dynamically via `Module.create/3`.
pub(super) fn eval_remote(
    form: &Term,
    s: &ExState,
    top: &Env,
) -> Expanded<Vec<(String, Term, i64)>> {
    let (expanded, _, _) = expand(form, s.clone(), eval_env(top))?;
    attributes::run("Elixir.Kernel", top, &expanded)
        .map_err(|err| Stop::Unsupported(format!("top-level call: {err:?}")))?;
    Ok(std::mem::take(
        &mut *top.body_eval.created_modules.borrow_mut(),
    ))
}

/// Evaluate a top-level `lhs = rhs` assignment, recording its variables in
/// `s` and `top.body_bindings`.
pub(super) fn bind(form: &Term, s: &mut ExState, top: &mut Env) -> Expanded<()> {
    let upper = s.clone();
    let (expanded, next_s, _) = expand(form, s.clone().prepare_write_always(), eval_env(top))?;
    *s = next_s.close_write(&upper);
    attributes::run("Elixir.Kernel", top, &expanded)
        .map_err(|err| Stop::Unsupported(format!("top-level assignment: {err:?}")))?;
    Ok(())
}

/// Evaluate a top-level `for pat <- enum_expr do body end` comprehension,
/// invoking `run_body` in a scoped environment for each yielded element.
pub(super) fn comprehension<F>(
    args: &[Term],
    s: &ExState,
    top: &Env,
    run_body: &mut F,
) -> Expanded<Option<Rejection>>
where
    F: FnMut(&Term, &mut ExState, &mut Env) -> Expanded<Option<Rejection>>,
{
    let Some((options, generators)) = args.split_last() else {
        return unsupported("a top-level for without clauses");
    };
    let Some(body) = meta::get(options, "do") else {
        return unsupported("a top-level for without do");
    };
    run_generators(generators, body, s, top, run_body)
}

fn run_generators<F>(
    generators: &[Term],
    body: &Term,
    s: &ExState,
    top: &Env,
    run_body: &mut F,
) -> Expanded<Option<Rejection>>
where
    F: FnMut(&Term, &mut ExState, &mut Env) -> Expanded<Option<Rejection>>,
{
    let Some((first, rest)) = generators.split_first() else {
        let mut body_s = s.clone();
        let mut body_top = scoped_env(top);
        return run_body(body, &mut body_s, &mut body_top);
    };
    let Some((Term::Atom(op), _, parts)) = triple(first) else {
        return unsupported("a top-level for with an unsupported clause");
    };
    let Some([pattern, source]) = list(parts).filter(|_| op == "<-") else {
        return unsupported("a top-level for without a generator");
    };
    let (expanded_source, _, _) = expand(source, s.clone(), eval_env(top))?;
    let value = attributes::run("Elixir.Kernel", top, &expanded_source)
        .map_err(|err| Stop::Unsupported(format!("top-level for generator: {err:?}")))?;
    let Value::List { items, tail: None } = value else {
        return unsupported("a top-level for over a non-list enumerable");
    };
    for item in items {
        let Some(term) = item.to_term() else {
            return unsupported("a top-level for yielding a non-literal value");
        };
        let literal = attributes::quote(&term)?;
        let assign = Term::call(
            Term::atom("="),
            Term::list(vec![]),
            Term::list(vec![pattern.clone(), literal]),
        );
        let mut loop_s = s.clone();
        let mut loop_top = scoped_env(top);
        bind(&assign, &mut loop_s, &mut loop_top)?;
        if let Some(rejection) = run_generators(rest, body, &loop_s, &loop_top, run_body)? {
            return Ok(Some(rejection));
        }
    }
    Ok(None)
}

fn scoped_env(top: &Env) -> Env {
    let mut env = top.clone();
    env.body_eval = Rc::new(crate::state::BodyEval {
        bindings: RefCell::new(top.body_eval.bindings.borrow().clone()),
        generated_defs: RefCell::default(),
        created_modules: RefCell::default(),
    });
    env
}

/// Replace `unquote(expr)` forms inside a top-level generated declaration
/// body with their evaluated values from `top.body_bindings`.
pub(super) fn substitute_unquotes(form: &Term, s: &ExState, top: &Env) -> Expanded<Term> {
    if let Some((Term::Atom(name), _, args)) = triple(form)
        && let Some(args) = list(args)
    {
        if name == "quote" {
            return Ok(form.clone());
        }
        if name == "unquote"
            && let [expr] = args
        {
            let (expanded, _, _) = expand(expr, s.clone(), eval_env(top))?;
            let value = attributes::run("Elixir.Kernel", top, &expanded)
                .map_err(|err| Stop::Unsupported(format!("top-level unquote: {err:?}")))?;
            let Some(term) = value.to_term() else {
                return unsupported("a top-level unquote holding a function");
            };
            return attributes::quote(&term);
        }
    }
    match form {
        Term::Tuple(items) => Ok(Term::Tuple(
            items
                .iter()
                .map(|item| substitute_unquotes(item, s, top))
                .collect::<Expanded<_>>()?,
        )),
        Term::List { items, tail } => {
            let items = items
                .iter()
                .map(|item| substitute_unquotes(item, s, top))
                .collect::<Expanded<_>>()?;
            let tail = match tail {
                Some(tail) => Some(Box::new(substitute_unquotes(tail, s, top)?)),
                None => None,
            };
            Ok(Term::List { items, tail })
        }
        Term::Map(entries) => {
            let entries = entries
                .iter()
                .map(|(k, v)| {
                    Ok((
                        substitute_unquotes(k, s, top)?,
                        substitute_unquotes(v, s, top)?,
                    ))
                })
                .collect::<Expanded<_>>()?;
            Ok(Term::Map(entries))
        }
        other => Ok(other.clone()),
    }
}

pub(super) fn store_clause(
    form: &Term,
    env: &Env,
    definitions: &mut crate::functions::Definitions,
) -> Expanded<()> {
    let file = env.attributes.borrow_mut().take_file();
    store_at(form, env, file, definitions)
}

pub(super) fn store_at(
    form: &Term,
    env: &Env,
    file: Option<Term>,
    definitions: &mut crate::functions::Definitions,
) -> Expanded<()> {
    let clause = crate::kernel_macros::function_clause(form, env)?;
    crate::functions::store_definition(
        clause.kind,
        &clause.head,
        clause.body,
        &clause.env,
        file,
        definitions,
    )?;
    super::callbacks::Callback::run_on_definition(
        clause.kind,
        &clause.head,
        clause.body,
        &clause.env,
    )?;
    env.attributes.borrow_mut().consume_doc();
    Ok(())
}

pub(super) fn nested_module(
    module: &str,
    args: &Term,
    e: &mut Env,
) -> Expanded<super::Declaration> {
    let Some([alias, options]) = list(args) else {
        return unsupported("a nested module without a body");
    };
    let Some(child_body) = super::do_block(options) else {
        return unsupported("options on a nested module");
    };
    let Some((head, _, parts)) = triple(alias) else {
        return unsupported("a nested module with a computed name");
    };
    let Some([Term::Atom(part)]) = list(parts) else {
        return unsupported("a nested module without a simple alias");
    };
    if atom(head) != Some("__aliases__") || part == "Elixir" {
        return unsupported("a nested module without a relative alias");
    }
    let child = format!("{module}.{part}");
    let child_meta = crate::kernel_macros::defmodule(alias, e);
    e.counter.set(e.counter.get() + 1);
    std::rc::Rc::make_mut(&mut e.context_modules).insert(0, child.clone());
    let key = format!("Elixir.{part}");
    let aliases = Rc::make_mut(&mut e.aliases);
    aliases.retain(|(name, _)| *name != key);
    aliases.push((key, child.clone()));
    Ok(super::Declaration {
        meta: child_meta,
        module: child,
        body: child_body.clone(),
        implementation: None,
    })
}

pub(super) fn is_top_var(term: &Term) -> Option<&str> {
    match triple(term) {
        Some((Term::Atom(name), _, Term::Atom(_))) if atom(&Term::atom(name)).is_some() => {
            Some(name.as_str())
        }
        _ => None,
    }
}
