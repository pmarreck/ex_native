//! Collect possible module names independently for each configured leaf.
//! The generated loader still evaluates the original expression exactly
//! once. A dynamic alternative cannot be justified by a literal sibling.
use super::{BootValue, BootWrite, Term, atom, get, list, literal, triple, tuple};
use std::collections::BTreeMap;

pub(super) type Locals = BTreeMap<String, Vec<BootWrite>>;

fn variable(term: &Term) -> Option<&str> {
    let (name, _, context) = triple(term)?;
    (atom(context) == Some("nil")).then_some(atom(name)?)
}

// Keep the values at assignment time. Rebinding a variable later cannot
// change the contents of a keyword list built from an earlier version.
pub(super) fn assign(locals: &mut Locals, pattern: &Term, value: &Term) {
    let mut result = Vec::new();
    if let Some((op, _, args)) = triple(value)
        && atom(op) == Some("=")
        && let Some([inner, right]) = list(args)
    {
        assign(locals, inner, right);
        record(locals, &mut result, Vec::new(), inner);
    } else {
        invalidate(locals, value);
        record(locals, &mut result, Vec::new(), value);
    }
    if let Some(name) = variable(pattern) {
        locals.insert(name.to_owned(), result);
    } else {
        locals.clear();
    }
}

// Unknown nested assignments may rebind a captured value. Forget the
// affected name instead of validating a later use against a stale value.
pub(super) fn invalidate(locals: &mut Locals, value: &Term) {
    if locals.is_empty() {
        return;
    }
    if let Some((op, _, args)) = triple(value)
        && atom(op) == Some("=")
        && let Some([pattern, _]) = list(args)
    {
        match variable(pattern) {
            Some(key) => {
                locals.remove(key);
            }
            None => locals.clear(),
        }
    }
    if let Term::Tuple(items) | Term::List { items, .. } = value {
        for item in items {
            invalidate(locals, item);
        }
    }
}

pub(super) fn record(locals: &Locals, out: &mut Vec<BootWrite>, path: Vec<String>, term: &Term) {
    if let Some(name) = variable(term)
        && let Some(writes) = locals.get(name)
    {
        for write in writes {
            let mut next = path.clone();
            next.extend_from_slice(&write.path);
            out.push(BootWrite {
                path: next,
                value: write.value.clone(),
            });
        }
        return;
    }
    if let Some((op, _, args)) = triple(term)
        && matches!(atom(op), Some("if" | "unless"))
        && let Some([_, branches]) = list(args)
        && let Some(yes) = get(branches, "do")
    {
        let mut left = Vec::new();
        let mut right = Vec::new();
        record(locals, &mut left, path.clone(), yes);
        if let Some(no) = get(branches, "else") {
            record(locals, &mut right, path, no);
        }
        out.extend(join(left, right));
        return;
    }
    // A literal key in Keyword.put/3 replaces the entire subtree of
    // that field. Preserve the other fields, including their sites.
    if let Some((target, _, args)) = triple(term)
        && let Some((dot, _, receiver)) = triple(target)
        && atom(dot) == Some(".")
        && let Some([module, function]) = list(receiver)
        && atom(function) == Some("put")
        && literal(module).as_deref() == Some("Elixir.Keyword")
        && let Some([options, Term::Atom(key), value]) = list(args)
    {
        let mut prior = Vec::new();
        record(locals, &mut prior, path.clone(), options);
        let mut field = path;
        field.push(key.clone());
        out.extend(prior.into_iter().filter(|w| !w.path.starts_with(&field)));
        record(locals, out, field, value);
        return;
    }
    if let Some(items) = list(term)
        && let Some(fields) = items
            .iter()
            .map(|pair| {
                let [Term::Atom(key), value] = tuple(pair) else {
                    return None;
                };
                Some((key, value))
            })
            .collect::<Option<Vec<_>>>()
    {
        out.push(BootWrite {
            path: path.clone(),
            value: BootValue::Keyword,
        });
        for (key, value) in fields {
            let mut child = path.clone();
            child.push(key.clone());
            record(locals, out, child, value);
        }
        return;
    }
    let value = if let Some(name) = literal(term) {
        let site = triple(term).and_then(|(_, meta, _)| crate::direct::receivers::position(meta));
        BootValue::Choices(vec![(name, site)])
    } else {
        BootValue::Dynamic
    };
    out.push(BootWrite { path, value });
}

/// Match keys by path, independent of keyword order. A missing key can
/// inherit a previous value through Config's recursive merge. Unless both
/// sides establish the leaf, its new value is not proven.
pub(super) fn join(left: Vec<BootWrite>, right: Vec<BootWrite>) -> Vec<BootWrite> {
    use BootValue::{Choices, Dynamic, Keyword};
    let mut paths = BTreeMap::<_, [Option<BootValue>; 2]>::new();
    for (index, writes) in [left, right].into_iter().enumerate() {
        for BootWrite { path, value } in writes {
            let entry = &mut paths.entry(path).or_default()[index];
            *entry = Some(if entry.is_none() { value } else { Dynamic });
        }
    }
    paths
        .into_iter()
        .map(|(path, pair)| {
            let value = match pair {
                [Some(Choices(mut a)), Some(Choices(b))] => {
                    a.extend(b);
                    Choices(a)
                }
                [Some(Keyword), Some(Keyword)] => Keyword,
                _ => Dynamic,
            };
            BootWrite { path, value }
        })
        .collect()
}
