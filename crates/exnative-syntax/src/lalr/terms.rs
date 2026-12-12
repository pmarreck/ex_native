//! Reading and building the Erlang terms the grammar's actions pass
//! around: tokens (`{Category, {Line, Column, Extra}, Value}`), quoted
//! nodes (`{Op, Meta, Args}`), lists and pairs. A shape the grammar rules
//! out is a bug in the parser, and panics.

use crate::term::{Integer, Term};

pub(super) fn nil() -> Term {
    Term::atom("nil")
}

pub(super) fn elements(term: &Term) -> &[Term] {
    match term {
        Term::Tuple(items) => items,
        other => panic!("not a tuple: {other:?}"),
    }
}

/// Element `i` (from 0) of a tuple, as Erlang's `element(i + 1, T)`.
pub(super) fn el(term: &Term, i: usize) -> &Term {
    elements(term)
        .get(i)
        .unwrap_or_else(|| panic!("no element {i} in {term:?}"))
}

pub(super) fn is_atom(term: &Term, name: &str) -> bool {
    matches!(term, Term::Atom(a) if a == name)
}

pub(super) fn items(term: &Term) -> &[Term] {
    match term {
        Term::List { items, tail: None } => items,
        other => panic!("not a proper list: {other:?}"),
    }
}

pub(super) fn into_items(term: Term) -> Vec<Term> {
    match term {
        Term::List { items, tail: None } => items,
        other => panic!("not a proper list: {other:?}"),
    }
}

pub(super) fn is_list(term: &Term) -> bool {
    matches!(term, Term::List { tail: None, .. })
}

/// Whether `term` is `[]`, without assuming it is a list: a quoted node's
/// arguments are `nil` for a variable.
pub(super) fn is_empty_list(term: &Term) -> bool {
    matches!(term, Term::List { items, tail: None } if items.is_empty())
}

/// `lists:reverse/1`.
pub(super) fn reverse(term: Term) -> Term {
    let mut items = into_items(term);
    items.reverse();
    Term::list(items)
}

/// `[Head | Tail]`.
pub(super) fn cons(head: Term, tail: Term) -> Term {
    let mut items = vec![head];
    items.extend(into_items(tail));
    Term::list(items)
}

/// `Left ++ Right` on proper lists.
pub(super) fn append(left: Term, right: Term) -> Term {
    let mut items = into_items(left);
    items.extend(into_items(right));
    Term::list(items)
}

pub(super) fn small(term: &Term) -> Option<i64> {
    match term {
        Term::Integer(Integer::Small(n)) => Some(*n),
        _ => None,
    }
}

/// `{Key, Value}`, a metadata entry.
pub(super) fn kv(key: &str, value: Term) -> Term {
    Term::tuple(vec![Term::atom(key), value])
}

/// A quoted node `{Op, Meta, Args}`.
pub(super) fn node(op: Term, meta: Vec<Term>, args: Term) -> Term {
    Term::tuple(vec![op, Term::list(meta), args])
}

/// A token's location, `{Line, Column, Extra}`.
pub(super) fn location(token: &Term) -> &Term {
    el(token, 1)
}

/// The value of a token or the arguments of a node: element 3.
pub(super) fn third(term: &Term) -> &Term {
    el(term, 2)
}

/// A metadata list's value for `key`, as `lists:keyfind/3`.
pub(super) fn keyfind<'a>(meta: &'a Term, key: &str) -> Option<&'a Term> {
    items(meta).iter().find_map(|entry| match entry {
        Term::Tuple(pair) if pair.len() == 2 && is_atom(&pair[0], key) => Some(&pair[1]),
        _ => None,
    })
}
