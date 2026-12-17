//! Adapt the Enumerable protocol's {:cont, accumulator} convention to
//! Enum.reduce/3. A source implementation controls traversal, so its calls,
//! effects and early termination must remain part of the program.
use super::{Lowering, closures, function, variable};
use crate::diagnostic::Span;
use crate::wire::{Expr, Function, Implementation, Node};
use exnative_syntax::term::Term;
use std::collections::BTreeSet;

pub(super) fn implementation(name: &str) -> bool {
    name.starts_with("Elixir.Enumerable.")
}

pub(super) fn helper_name(used: &mut BTreeSet<String>, stem: &str) -> String {
    for i in 0.. {
        let name = format!("__exnative_{stem}_{i}");
        if used.insert(name.clone()) {
            return name;
        }
    }
    unreachable!()
}

pub(super) fn add(functions: &mut Vec<Function>) {
    let mut wrappers = vec![];
    for f in functions.iter() {
        let Some(owner) = f.module_atom.as_deref() else {
            continue;
        };
        if !implementation(owner)
            || f.name != "reduce"
            || f.arity != 3
            || !f.public
            || f.native_helper
        {
            continue;
        }
        if functions
            .iter()
            .any(|other| other.module_atom == f.module_atom && other.enumerable_source.is_some())
        {
            continue;
        }
        let mut used = functions
            .iter()
            .filter(|other| other.module_atom == f.module_atom)
            .map(|other| other.name.clone())
            .collect();
        let name = helper_name(&mut used, "enumerable_reduce");
        let step = helper_name(&mut used, "enumerable_continue");
        let expr = |label: &str, node| Expr {
            id: format!("{}.{name}/3.{label}", f.module),
            span: f.span.clone(),
            node,
        };
        let arg = |label: &str, version| expr(label, Node::Variable { version });
        let cont = |label: &str, value| {
            let tag = expr(
                &format!("{label}.tag"),
                Node::Atom {
                    value: "cont".into(),
                    inspected: None,
                    ansi: None,
                },
            );
            expr(
                label,
                Node::Tuple {
                    items: vec![tag, value],
                },
            )
        };
        let result = expr(
            "next",
            Node::Invoke {
                callee: Box::new(arg("step", 2)),
                args: vec![arg("item", 3), arg("accumulator", 4)],
            },
        );
        let mut callback = function(
            owner,
            &step,
            3,
            f.span.clone(),
            Implementation::Direct {
                params: vec![2, 3, 4],
                body: cont("next_state", result),
            },
        );
        callback.lifted = true;
        wrappers.push(callback);

        let closure = expr(
            "continue",
            Node::Closure {
                name: step,
                arity: 2,
                captures: vec![arg("callback", 2)],
            },
        );
        let call = expr(
            "reduce",
            Node::Call {
                module: None,
                name: "reduce".into(),
                args: vec![
                    arg("source", 0),
                    cont("initial_state", arg("initial", 1)),
                    closure,
                ],
            },
        );
        let mut wrapper = function(
            owner,
            &name,
            3,
            f.span.clone(),
            Implementation::Direct {
                params: vec![0, 1, 2],
                body: call,
            },
        );
        wrapper.lifted = true;
        wrapper.enumerable_reduce_wrapper = true;
        wrappers.push(wrapper);
    }
    functions.extend(wrappers)
}

/// A single unguarded variable generator can use the source protocol to
/// collect a list. Build [body | acc] inside a closure, so each iteration
/// sees its own item and captures exactly the outer variables it reads.
pub(super) fn collect(
    pattern: &Term,
    body: &Term,
    id: &str,
    span: &Span,
    refs: &mut Lowering,
) -> Result<Option<Box<Expr>>, String> {
    if !refs.source_reducers || variable(pattern).is_none() {
        return Ok(None);
    }
    let name = helper_name(&mut refs.reserved, "for_step");
    let acc = Term::call(
        Term::atom("acc"),
        Term::keywords(vec![("version", Term::int(i64::from(refs.binding_limit)))]),
        Term::atom("nil"),
    );
    let args = Term::list(vec![pattern.clone(), acc.clone()]);
    let cons = Term::call(
        Term::atom("|"),
        Term::list(vec![]),
        Term::list(vec![body.clone(), acc]),
    );
    let clause = Term::call(
        Term::atom("->"),
        Term::list(vec![]),
        Term::list(vec![args, Term::list(vec![cons])]),
    );
    let id = format!("{id}.for.reducer");
    let node = closures::lift_named(name, &[clause], &id, span, refs)?;
    Ok(Some(Box::new(Expr {
        id,
        span: span.clone(),
        node,
    })))
}
