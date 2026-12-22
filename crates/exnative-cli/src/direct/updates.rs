//! Map updates evaluate every key and value in source order. The checks
//! for missing keys then use term order within each run of literal keys.
//! An unknown key separates runs and stays in its original position.
use super::{Lowering, bits, expression, expressions::list_parts, tuple, variable};
use crate::diagnostic::Span;
use crate::wire::Node;
use exnative_eval::{
    order::compare_exact,
    value::{Value, cons},
};
use exnative_expander::meta::{atom, list, triple};
use exnative_syntax::term::Term;

fn literal(term: &Term, refs: &Lowering) -> Option<Value> {
    if let Some(version) = variable(term) {
        return refs
            .literals
            .get(&version)
            .map(|binding| binding.value.clone());
    }
    let items = |parts: &[Term]| {
        parts
            .iter()
            .map(|v| literal(v, refs))
            .collect::<Option<Vec<_>>>()
    };
    match term {
        Term::List { items, tail } => {
            let (items, tail) = list_parts(items, tail.as_deref());
            let values = items
                .into_iter()
                .map(|item| literal(item, refs))
                .collect::<Option<Vec<_>>>()?;
            Some(match tail {
                Some(last) => cons(values, literal(last, refs)?),
                None => Value::list(values),
            })
        }
        Term::Tuple(parts) if parts.len() == 2 => Some(Value::tuple(items(parts)?)),
        Term::Tuple(_) => {
            let (op, _, args) = triple(term)?;
            match atom(op)? {
                "{}" => Some(Value::tuple(items(list(args)?)?)),
                "<<>>" => Some(Value::bitstring(bits::constant_parts(list(args)?)?)),
                _ => None,
            }
        }
        Term::Map(_) => None,
        _ => Value::from_term(term),
    }
}

pub(super) fn bind(left: &Term, right: &Term, span: &Span, refs: &mut Lowering) {
    if let Some(version) = variable(left)
        && let Some(value) = literal(right, refs)
    {
        let origin = if exnative_expander::meta::is_literal(right) {
            exnative_expander::quoted::to_string(right).map(|text| (span.clone(), text))
        } else {
            None
        };
        refs.literals.insert(
            version,
            super::call_types::condition::BoundLiteral { value, origin },
        );
    }
}

pub(super) fn batch(
    base: &Term,
    changes: &[Term],
    id: &str,
    span: &Span,
    refs: &mut Lowering,
) -> Result<Node, String> {
    let map = Box::new(expression(base, format!("{id}.map"), span, refs)?);
    let mut entries = Vec::new();
    let mut order = Vec::new();
    let mut run = Vec::new();
    let flush = |run: &mut Vec<(usize, Value)>, order: &mut Vec<usize>| {
        run.sort_by(|(_, a), (_, b)| compare_exact(a, b));
        order.extend(run.drain(..).map(|(i, _)| i));
    };
    for (index, pair) in changes.iter().enumerate() {
        let [key, value] = tuple(pair) else {
            return Err(format!("{id}: invalid map update entry"));
        };
        if let Some(known) = literal(key, refs) {
            run.push((index, known));
        } else {
            flush(&mut run, &mut order);
            order.push(index);
        }
        entries.push((
            expression(key, format!("{id}.{index}.key"), span, refs)?,
            expression(value, format!("{id}.{index}.value"), span, refs)?,
        ));
    }
    flush(&mut run, &mut order);
    Ok(Node::MapUpdateBatch {
        map,
        entries,
        order,
    })
}
