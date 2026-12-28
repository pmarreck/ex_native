//! Evaluate unquoted fragments when a module stores a definition.
//! Keep the syntax and metadata of the rest of the form intact.

use exnative_syntax::term::Term;

use crate::attributes;
use crate::kernel_macros;
use crate::meta::{atom, list, triple};
use crate::quote::brace;
use crate::state::{Env, ExState};
use crate::{Expanded, unsupported};

/// A macro in statement position can return a list of quoted declarations.
/// Each element sees preceding directives, but reads bindings from before
/// the list, just as in expand_list_literal. Keep the unvisited siblings
/// on the existing work stack so nested lists need no Rust recursion.
pub(super) enum Pending {
    Form(Term, usize),
    Siblings(std::vec::IntoIter<Term>, usize, Box<ExState>),
}

impl Pending {
    // @big_o {"function":"exnative_expander::definitions::fragments::Pending::next","id":"module_list_siblings","n":"forms and list boundaries","m":"maximum bindings per scope plus one","work":"form visits and binding copies across traversal","model":"O(n*m)"}
    pub(super) fn next(stack: &mut Vec<Self>, state: &mut ExState) -> Option<(Term, usize)> {
        while let Some(entry) = stack.pop() {
            match entry {
                Self::Form(Term::List { items, tail: None }, depth)
                    if depth > 0
                        && !matches!(items.last().and_then(triple), Some((Term::Atom(op), _, _)) if op == "|") =>
                {
                    let upper = Box::new(state.clone());
                    *state = std::mem::take(state).prepare_write_always();
                    stack.push(Self::Siblings(items.into_iter(), depth, upper));
                }
                Self::Siblings(mut rest, depth, upper) => {
                    if let Some(form) = rest.next() {
                        *state = std::mem::take(state).reset_read(&upper);
                        stack.push(Self::Siblings(rest, depth, upper));
                        stack.push(Self::Form(form, depth));
                    } else {
                        *state = std::mem::take(state).close_write(&upper);
                    }
                }
                Self::Form(form, depth) => return Some((form, depth)),
            }
        }
        None
    }
}

/// A `def`/`defp`/`defmacro`/`defmacrop` called inside a module-body expression
/// (`Enum.reduce`, `Enum.each`, `for` with `case`, etc.): expand its unquoted
/// template in the current lexical scope and emit a host call that records the
/// resulting definition as the expression executes.
pub(crate) fn expand_in_code(
    name: &str,
    meta: &Term,
    args: &[Term],
    s: crate::state::ExState,
    e: Env,
    qualified: bool,
) -> Expanded<crate::expand::Out> {
    let Some(module) = e.module.clone() else {
        return unsupported(format!("a call to the macro Kernel.{name}/{}", args.len()));
    };
    let args_term = Term::list(args.to_vec());
    let form = Term::call(Term::atom(name), meta.clone(), args_term.clone());
    let def_env = kernel_macros::capture_at(name, &args_term, &e, qualified);
    let env_id = {
        let mut defs = e.body_eval.generated_defs.borrow_mut();
        let id = defs.envs.len();
        defs.envs.push(def_env);
        id
    };
    let tmpl = template(&form)?;
    let (expanded_tmpl, s, e) = crate::expand::expand(&tmpl, s, e)?;
    let at_line = Term::keywords(vec![("line", Term::int(crate::meta::line(meta)))]);
    let dot = Term::call(
        Term::atom("."),
        at_line.clone(),
        Term::list(vec![
            Term::atom("Elixir.ExNative.Module"),
            Term::atom("__store_definition__"),
        ]),
    );
    let call = Term::call(
        dot,
        at_line,
        Term::list(vec![
            Term::atom(&module),
            Term::int(env_id as i64),
            expanded_tmpl,
        ]),
    );
    Ok((call, s, e))
}

/// Code building a definition from the module's values. A nested quote
/// retains its own unquotes for the function or macro that executes it.
pub(super) fn template(form: &Term) -> Expanded<Term> {
    if let Some((head, call_meta, call_args)) = triple(form)
        && let Some((dot_head, _, dot_unq_args)) = triple(head)
        && let Some((Term::Atom(dot), dot_meta, dot_parts)) = triple(dot_head)
        && dot == "."
        && let Some([left, Term::Atom(right)]) = list(dot_parts)
        && right == "unquote"
        && let Some([name_expr]) = list(dot_unq_args)
    {
        let dot_call = brace(vec![
            Term::atom("."),
            attributes::quote(dot_meta)?,
            Term::list(vec![template(left)?, name_expr.clone()]),
        ]);
        return Ok(brace(vec![
            dot_call,
            attributes::quote(call_meta)?,
            template(call_args)?,
        ]));
    }
    if let Some((head @ Term::Atom(name), meta, args)) = triple(form)
        && let Some(args) = list(args)
    {
        match (name.as_str(), args) {
            ("unquote", [value]) => return Ok(value.clone()),
            ("unquote_splicing", _) => return unsupported("a splice in a definition"),
            ("quote", [_]) => return attributes::quote(form),
            ("quote", [options, body]) => {
                return Ok(brace(vec![
                    head.clone(),
                    attributes::quote(meta)?,
                    Term::list(vec![template(options)?, attributes::quote(body)?]),
                ]));
            }
            _ => {}
        }
    }
    match form {
        Term::Tuple(items) => Ok(brace(items.iter().map(template).collect::<Expanded<_>>()?)),
        Term::List { items, tail: None } => template_list(items, None),
        Term::List {
            items,
            tail: Some(tail),
        } => template_list(items, Some(tail)),
        _ => attributes::quote(form),
    }
}

fn template_list(items: &[Term], tail: Option<&Term>) -> Expanded<Term> {
    let has_splice = items.iter().any(|item| {
        matches!(
            triple(item),
            Some((Term::Atom(name), _, args)) if name == "unquote_splicing" && matches!(list(args), Some([_]))
        )
    });
    if !has_splice && tail.is_none() {
        return Ok(Term::list(
            items.iter().map(template).collect::<Expanded<_>>()?,
        ));
    }
    let mut parts: Vec<Term> = Vec::new();
    let mut chunk: Vec<Term> = Vec::new();
    for item in items {
        if let Some((Term::Atom(name), _, args)) = triple(item)
            && name == "unquote_splicing"
            && let Some([spliced]) = list(args)
        {
            if !chunk.is_empty() {
                parts.push(Term::list(std::mem::take(&mut chunk)));
            }
            parts.push(spliced.clone());
        } else {
            chunk.push(template(item)?);
        }
    }
    if !chunk.is_empty() {
        parts.push(Term::list(chunk));
    }
    let mut result = match tail {
        Some(tail) => template(tail)?,
        None => parts.pop().unwrap_or_else(|| Term::list(vec![])),
    };
    while let Some(left) = parts.pop() {
        let dot = Term::call(
            Term::atom("."),
            Term::list(vec![]),
            Term::list(vec![Term::atom("erlang"), Term::atom("++")]),
        );
        result = Term::call(dot, Term::list(vec![]), Term::list(vec![left, result]));
    }
    Ok(result)
}

/// A module-level comprehension with a suffix of definitions. Replace
/// the suffix with one list of templates, leaving iteration, matching, filters and
/// variable scoping to the ordinary expander and evaluator.
pub(super) fn comprehension(form: &Term, e: &Env) -> Expanded<Option<(Term, Vec<Env>)>> {
    let Some((head, meta, args)) = triple(form) else {
        return Ok(None);
    };
    let Some((options, generators)) = list(args).and_then(|items| items.split_last()) else {
        return Ok(None);
    };
    let Some([Term::Tuple(pair)]) = list(options) else {
        return Ok(None);
    };
    let [key, body] = pair.as_slice() else {
        return Ok(None);
    };
    if atom(key) != Some("do") {
        return Ok(None);
    }
    let forms = match triple(body) {
        Some((op, _, items)) if atom(op) == Some("__block__") => list(items).unwrap_or_default(),
        _ => std::slice::from_ref(body),
    };
    let is_definition = |form: &Term| matches!(triple(form), Some((Term::Atom(name), _, _)) if kernel_macros::defines_function(name));
    let Some(first) = forms.iter().position(is_definition) else {
        return Ok(None);
    };
    let (prefix, declarations) = forms.split_at(first);
    // A batch of templates loses which iteration set the source location.
    // Let the evaluator record it when each definition executes.
    if prefix.iter().any(|form| {
        matches!(triple(form), Some((Term::Atom(op), _, args)) if op == "@"
            && matches!(list(args), Some([attr]) if matches!(triple(attr), Some((Term::Atom(name), _, _)) if name == "file")))
    }) {
        return Ok(None);
    }
    if let Some(index) = declarations.iter().position(|form| !is_definition(form)) {
        if declarations[index..].iter().any(is_definition) {
            return unsupported("a comprehension with effects between generated definitions");
        }
        // Keep the iteration's result and the order of its expressions.
        // The expression expander records each definition as it executes.
        return Ok(None);
    }
    // Evaluate generators and assignments once per iteration. Collect all
    // sibling definitions before advancing to the next set of bindings.
    let mut envs = Vec::with_capacity(declarations.len());
    let mut templates = Vec::with_capacity(declarations.len());
    for definition in declarations {
        let (Term::Atom(name), _, def_args) = triple(definition).expect("definition") else {
            unreachable!()
        };
        envs.push(kernel_macros::capture_definition(name, def_args, e));
        templates.push(template(definition)?);
    }
    let mut args = generators.to_vec();
    let mut result = Term::list(templates);
    if !prefix.is_empty() {
        let mut steps = prefix.to_vec();
        steps.push(result);
        result = Term::call(
            Term::atom("__block__"),
            Term::list(vec![]),
            Term::list(steps),
        );
    }
    args.push(Term::keywords(vec![("do", result)]));
    let value = Term::call(head.clone(), meta.clone(), Term::list(args));
    Ok(Some((value, envs)))
}

pub(super) fn evaluate(module: &str, e: &Env, expression: &Term) -> Expanded<Vec<Term>> {
    let value = attributes::run(module, e, expression).map_err(|reason| {
        crate::Stop::Unsupported(format!(
            "an unquoted definition fragment the evaluator cannot run: {reason:?}"
        ))
    })?;
    match value.to_term() {
        Some(Term::List { items, tail: None }) => Ok(items),
        _ => unsupported("a generated definition containing an unescapable value"),
    }
}

/// Enum.each can install one definition per element. Build the same
/// closure over the same enumerable, returning its quoted definition
/// instead. The evaluator matches the clause and binds the unquotes,
/// then the module stores the resulting forms in traversal order.
pub(super) fn each(form: &Term, e: &Env) -> Expanded<Option<(Term, Box<Env>)>> {
    let Some((head, meta, args)) = triple(form) else {
        return Ok(None);
    };
    let Some((dot, dot_meta, parts)) = triple(head) else {
        return Ok(None);
    };
    let Some([receiver, operation]) = list(parts) else {
        return Ok(None);
    };
    if atom(dot) != Some(".") || atom(operation) != Some("each") {
        return Ok(None);
    }
    let Some([items, callback]) = list(args) else {
        return Ok(None);
    };
    let Some((fun, fun_meta, clauses)) = triple(callback) else {
        return Ok(None);
    };
    let Some([clause]) = list(clauses) else {
        return Ok(None);
    };
    let Some((arrow, line, args)) = triple(clause) else {
        return Ok(None);
    };
    let Some([patterns, definition]) = list(args) else {
        return Ok(None);
    };
    let Some((Term::Atom(name), _, def_args)) = triple(definition) else {
        return Ok(None);
    };
    if atom(fun) != Some("fn")
        || atom(arrow) != Some("->")
        || !kernel_macros::defines_function(name)
        || super::module_name(receiver, e)? != "Elixir.Enum"
        || e.compiled.contains_key("Elixir.Enum")
        || e.library.defined_in_memory("Elixir.Enum")
    {
        return Ok(None);
    }
    let captured = kernel_macros::capture_definition(name, def_args, e);
    let clause = Term::call(
        arrow.clone(),
        line.clone(),
        Term::list(vec![patterns.clone(), template(definition)?]),
    );
    let callback = Term::call(fun.clone(), fun_meta.clone(), Term::list(vec![clause]));
    let call = crate::rewrite::remote(
        dot_meta,
        receiver.clone(),
        "map",
        meta,
        vec![items.clone(), callback],
    );
    Ok(Some((call, Box::new(captured))))
}

/// A module-body `if`/`unless` whose branches contain declarations. Only the
/// condition is expanded up front; the taken branch is collected after it runs.
pub(super) struct Conditional {
    pub condition: Term,
    negated: bool,
    then_branch: Option<Term>,
    else_branch: Option<Term>,
}

impl Conditional {
    pub(super) fn parse(name: &str, args: &Term) -> Option<Self> {
        let [cond, opts] = list(args)? else {
            return None;
        };
        let then_branch = crate::meta::get(opts, "do").cloned();
        let else_branch = crate::meta::get(opts, "else").cloned();
        let declares = then_branch.as_ref().is_some_and(has_declaration)
            || else_branch.as_ref().is_some_and(has_declaration);
        (declares && then_branch.is_some()).then(|| Self {
            condition: cond.clone(),
            negated: name == "unless",
            then_branch,
            else_branch,
        })
    }

    pub(super) fn select(self, module: &str, e: &Env) -> Expanded<Option<Term>> {
        let value = match attributes::run(module, e, &self.condition) {
            Ok(value) => value,
            Err(stop) => return unsupported(format!("a module expression stopped: {stop:?}")),
        };
        let truthy = !matches!(
            value,
            exnative_eval::Value::Atom(ref atom) if atom == "false" || atom == "nil"
        );
        Ok(if truthy ^ self.negated {
            self.then_branch
        } else {
            self.else_branch
        })
    }
}

fn has_declaration(form: &Term) -> bool {
    let Some((Term::Atom(name), _, args)) = triple(form) else {
        return false;
    };
    if name == "__block__" {
        return list(args).is_some_and(|items| items.iter().any(has_declaration));
    }
    matches!(
        name.as_str(),
        "def"
            | "defp"
            | "defmacro"
            | "defmacrop"
            | "defguard"
            | "defguardp"
            | "defmodule"
            | "defimpl"
            | "defstruct"
            | "defexception"
            | "defdelegate"
            | "defoverridable"
            | "use"
            | "alias"
            | "require"
            | "import"
            | "@"
            | "for"
            | "if"
            | "unless"
    )
}
