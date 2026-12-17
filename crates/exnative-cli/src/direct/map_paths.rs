//! Lower nested Map.update! calls to the backend's checked path operation.
//! The original traversal remains available for heterogeneous maps and
//! user definitions of Map. Only closure creation can move before lookup.
use super::{number, variable};
use exnative_expander::meta::{atom, list, triple};
use exnative_syntax::term::Term;

struct Step<'a> {
    head: &'a Term,
    meta: &'a Term,
    root: &'a Term,
    key: &'a Term,
    callback: &'a Term,
}

fn step(term: &Term) -> Option<Step<'_>> {
    let (head, meta, args) = triple(term)?;
    let (dot, _, receiver) = triple(head)?;
    let [module, name] = list(receiver)? else {
        return None;
    };
    if atom(dot)? != "." || atom(module)? != "Elixir.Map" || atom(name)? != "update!" {
        return None;
    }
    let [root, key, callback] = list(args)? else {
        return None;
    };
    atom(key)?;
    Some(Step {
        head,
        meta,
        root,
        key,
        callback,
    })
}

fn form<'a>(term: &'a Term, name: &str) -> Option<&'a [Term]> {
    let (op, _, args) = triple(term)?;
    (atom(op)? == name).then(|| list(args))?
}

fn nested(callback: &Term) -> Option<(u32, Step<'_>)> {
    let [clause] = form(callback, "fn")? else {
        return None;
    };
    let [args, body] = form(clause, "->")? else {
        return None;
    };
    let [param] = list(args)? else { return None };
    let binding = variable(param)?;
    let next = step(body)?;
    (variable(next.root)? == binding).then_some((binding, next))
}

fn unary(term: &Term) -> bool {
    if let Some([first, ..]) = form(term, "fn")
        && let Some([params, _]) = form(first, "->")
    {
        return matches!(list(params), Some([_]));
    }
    matches!(form(term,"&"),Some([capture]) if matches!(form(capture,"/"),Some([_,arity]) if number(arity)==Some(1)))
}

fn captures(term: &Term, bindings: &[u32]) -> bool {
    let uses = |t: &Term| captures(t, bindings);
    match term {
        Term::Tuple(items) => {
            variable(term).is_some_and(|v| bindings.contains(&v)) || items.iter().any(uses)
        }
        Term::List { items, tail } => items.iter().any(uses) || tail.as_deref().is_some_and(uses),
        Term::Map(entries) => entries.iter().any(|(k, v)| uses(k) || uses(v)),
        Term::Atom(_)
        | Term::Integer(_)
        | Term::Float(_)
        | Term::Binary(_)
        | Term::BitBinary { .. } => false,
    }
}

fn call(op: &str, args: Vec<Term>) -> Term {
    Term::call(Term::atom(op), Term::list(vec![]), Term::list(args))
}

fn param(version: usize) -> Term {
    Term::call(
        Term::atom("arg"),
        Term::keywords(vec![("version", Term::int(version as i64))]),
        Term::atom("nil"),
    )
}

fn closure(params: Vec<Term>, body: Term) -> Term {
    call("fn", vec![call("->", vec![Term::list(params), body])])
}

pub(super) fn fuse(term: &Term) -> Option<Term> {
    let mut path = vec![step(term)?];
    let mut inner = vec![];
    while let Some((binding, next)) = nested(path.last()?.callback) {
        path.push(next);
        inner.push(binding);
    }
    let callback = path.last()?.callback;
    if inner.is_empty() || !unary(callback) || captures(callback, &inner) {
        return None;
    }
    // This fallback has its own closed scope. Parameters 0 and 1 are
    // the original map and leaf callback. Each nested callback binds
    // its own submap. Neither original operand is evaluated twice.
    let mut fallback = param(1);
    for (index, part) in path.iter().enumerate().rev() {
        let map = param(if index == 0 { 0 } else { index + 1 });
        fallback = Term::call(
            part.head.clone(),
            part.meta.clone(),
            Term::list(vec![map.clone(), part.key.clone(), fallback]),
        );
        if index > 0 {
            fallback = closure(vec![map], fallback)
        }
    }
    let keys = call("{}", path.iter().map(|p| p.key.clone()).collect());
    let head = call(
        ".",
        vec![Term::atom("exnative_bif"), Term::atom("map_update_path")],
    );
    Some(Term::call(
        head,
        path[0].meta.clone(),
        Term::list(vec![
            path[0].root.clone(),
            keys,
            callback.clone(),
            closure(vec![param(0), param(1)], fallback),
        ]),
    ))
}
