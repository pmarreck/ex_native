//! Comparing an expansion with a recording: the canonical clause order the
//! oracle writes (tests/expander/oracle.exs), maps in Erlang's term order,
//! and the first difference.

use std::cmp::Ordering;

use exnative_syntax::term::{Integer, Term};

/// `ExpansionOracle.canonical/1`: in the payload, each definition whose
/// clauses all match literal arguments alone (atoms, numbers, binaries),
/// without guards, and never the same ones, with its clauses in the order
/// of their arguments; any other keeps Elixir's order. The oracle applies
/// it to every recording, so the comparison applies it to the expansion.
pub fn canonical(payload: Term) -> Term {
    let Term::Tuple(mut items) = payload else {
        return payload;
    };
    if items.len() == 3
        && let Term::Map(entries) = &mut items[1]
    {
        for (key, value) in entries.iter_mut() {
            if *key == Term::atom("definitions")
                && let Term::List {
                    items: definitions,
                    tail: None,
                } = value
            {
                for definition in definitions.iter_mut() {
                    disjoint_order(definition);
                }
            }
        }
    }
    Term::Tuple(items)
}

fn disjoint_order(definition: &mut Term) {
    let Term::Tuple(parts) = definition else {
        return;
    };
    let Some(Term::List {
        items: clauses,
        tail: None,
    }) = parts.get_mut(3)
    else {
        return;
    };
    let patterns: Vec<&[Term]> = clauses
        .iter()
        .filter_map(|clause| match clause {
            Term::Tuple(c) if c.len() == 4 && c[2] == Term::list(vec![]) => match &c[1] {
                Term::List {
                    items: args,
                    tail: None,
                } if args.iter().all(is_literal) => Some(args.as_slice()),
                _ => None,
            },
            _ => None,
        })
        .collect();
    let unique = patterns
        .iter()
        .enumerate()
        .all(|(i, a)| patterns[..i].iter().all(|b| a != b));
    if clauses.len() > 1 && patterns.len() == clauses.len() && unique {
        clauses.sort_by(|a, b| term_order(&clause_args(a), &clause_args(b)));
    }
}

fn clause_args(clause: &Term) -> Term {
    match clause {
        Term::Tuple(c) if c.len() == 4 => c[1].clone(),
        other => other.clone(),
    }
}

fn is_literal(term: &Term) -> bool {
    matches!(
        term,
        Term::Atom(_) | Term::Integer(_) | Term::Float(_) | Term::Binary(_)
    )
}

/// The term with every map's entries in Erlang's term order of their keys,
/// as a recording decodes them.
pub fn normalize(term: Term) -> Term {
    match term {
        Term::Tuple(items) => Term::Tuple(items.into_iter().map(normalize).collect()),
        Term::List { items, tail } => Term::List {
            items: items.into_iter().map(normalize).collect(),
            tail: tail.map(|tail| Box::new(normalize(*tail))),
        },
        Term::Map(entries) => {
            let mut entries: Vec<(Term, Term)> = entries
                .into_iter()
                .map(|(k, v)| (normalize(k), normalize(v)))
                .collect();
            entries.sort_by(|(a, _), (b, _)| term_order(a, b));
            Term::Map(entries)
        }
        other => other,
    }
}

/// The path to the first differing subterm and both subterms there, or
/// `None` when the terms are equal, as `exnative_syntax::diff` finds it but
/// descending into maps of the same keys, `.key` naming each value. Floats
/// compare by their bits.
pub fn difference(expected: &Term, actual: &Term) -> Option<(String, Term, Term)> {
    let mut path = String::new();
    walk(expected, actual, &mut path)
}

fn walk(expected: &Term, actual: &Term, path: &mut String) -> Option<(String, Term, Term)> {
    let here = |path: &str| {
        let at = if path.is_empty() {
            "root".to_owned()
        } else {
            path.to_owned()
        };
        Some((at, expected.clone(), actual.clone()))
    };
    let descend = |path: &mut String, step: String, left: &Term, right: &Term| {
        let length = path.len();
        path.push_str(&step);
        let found = walk(left, right, path);
        path.truncate(length);
        found
    };
    match (expected, actual) {
        (Term::Tuple(left), Term::Tuple(right)) if left.len() == right.len() => left
            .iter()
            .zip(right)
            .enumerate()
            .find_map(|(index, (l, r))| descend(path, format!("[{index}]"), l, r)),
        (
            Term::List {
                items: left,
                tail: left_tail,
            },
            Term::List {
                items: right,
                tail: right_tail,
            },
        ) if left.len() == right.len() => {
            let found = left
                .iter()
                .zip(right)
                .enumerate()
                .find_map(|(index, (l, r))| descend(path, format!("[{index}]"), l, r));
            match (found, left_tail, right_tail) {
                (Some(found), _, _) => Some(found),
                (None, None, None) => None,
                (None, Some(l), Some(r)) => descend(path, ".tail".into(), l, r),
                _ => here(path),
            }
        }
        (Term::Map(left), Term::Map(right))
            if left.len() == right.len()
                && left.iter().zip(right).all(|((a, _), (b, _))| a == b) =>
        {
            left.iter().zip(right).find_map(|((key, l), (_, r))| {
                let name = match key {
                    Term::Atom(name) => name.clone(),
                    other => exnative_syntax::diff::elixir_like(other),
                };
                descend(path, format!(".{name}"), l, r)
            })
        }
        (Term::Float(left), Term::Float(right)) if left.to_bits() == right.to_bits() => None,
        (Term::Float(_), _) | (_, Term::Float(_)) => here(path),
        _ if expected == actual => None,
        _ => here(path),
    }
}

/// Erlang's term order: number < atom < tuple < map < list < bitstring,
/// numbers by value, atoms and binaries by their bytes, tuples by size
/// then elements, lists element by element.
pub fn term_order(a: &Term, b: &Term) -> Ordering {
    let rank = |term: &Term| match term {
        Term::Integer(_) | Term::Float(_) => 0,
        Term::Atom(_) => 1,
        Term::Tuple(_) => 2,
        Term::Map(_) => 3,
        Term::List { .. } => 4,
        Term::Binary(_) | Term::BitBinary { .. } => 5,
    };
    match (a, b) {
        (Term::Integer(x), Term::Integer(y)) => integer_order(x, y),
        (Term::Float(x), Term::Float(y)) => x.total_cmp(y),
        (Term::Integer(x), Term::Float(y)) => {
            integer_value(x).partial_cmp(y).unwrap_or(Ordering::Equal)
        }
        (Term::Float(x), Term::Integer(y)) => {
            x.partial_cmp(&integer_value(y)).unwrap_or(Ordering::Equal)
        }
        (Term::Atom(x), Term::Atom(y)) => x.as_bytes().cmp(y.as_bytes()),
        (Term::Binary(x), Term::Binary(y)) => x.cmp(y),
        (Term::Tuple(x), Term::Tuple(y)) => {
            x.len().cmp(&y.len()).then_with(|| elements_order(x, y))
        }
        (Term::List { items: x, .. }, Term::List { items: y, .. }) => {
            elements_order(x, y).then_with(|| x.len().cmp(&y.len()))
        }
        (Term::Map(x), Term::Map(y)) => x.len().cmp(&y.len()),
        _ => rank(a).cmp(&rank(b)),
    }
}

fn elements_order(x: &[Term], y: &[Term]) -> Ordering {
    x.iter()
        .zip(y)
        .map(|(a, b)| term_order(a, b))
        .find(|ordering| *ordering != Ordering::Equal)
        .unwrap_or(Ordering::Equal)
}

fn integer_order(x: &Integer, y: &Integer) -> Ordering {
    let (xn, xm) = x.sign_and_magnitude();
    let (yn, ym) = y.sign_and_magnitude();
    let magnitude = xm
        .len()
        .cmp(&ym.len())
        .then_with(|| xm.iter().rev().cmp(ym.iter().rev()));
    match (xn, yn) {
        (false, true) => Ordering::Greater,
        (true, false) => Ordering::Less,
        (false, false) => magnitude,
        (true, true) => magnitude.reverse(),
    }
}

fn integer_value(x: &Integer) -> f64 {
    match x {
        Integer::Small(value) => *value as f64,
        Integer::Big {
            negative,
            magnitude,
        } => {
            let value = magnitude
                .iter()
                .rev()
                .fold(0.0, |acc, &byte| acc * 256.0 + f64::from(byte));
            if *negative { -value } else { value }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_terms_as_erlang_does() {
        let atom = Term::atom;
        assert_eq!(term_order(&Term::int(2), &atom("a")), Ordering::Less);
        assert_eq!(term_order(&atom("b"), &atom("a")), Ordering::Greater);
        assert_eq!(term_order(&Term::int(-3), &Term::int(2)), Ordering::Less);
        assert_eq!(term_order(&Term::Float(1.5), &Term::int(2)), Ordering::Less);
        assert_eq!(term_order(&atom("z"), &Term::binary("a")), Ordering::Less);
        assert_eq!(
            term_order(
                &Term::list(vec![atom("a")]),
                &Term::list(vec![atom("a"), atom("b")])
            ),
            Ordering::Less
        );
    }

    #[test]
    fn canonical_orders_only_disjoint_literal_clauses() {
        let clause = |arg: Term, guards: Vec<Term>| {
            Term::tuple(vec![
                Term::list(vec![]),
                Term::list(vec![arg]),
                Term::list(guards),
                Term::atom("ok"),
            ])
        };
        let payload = |clauses: Vec<Term>| {
            let definition = Term::tuple(vec![
                Term::atom("f"),
                Term::atom("def"),
                Term::list(vec![]),
                Term::list(clauses),
            ]);
            Term::tuple(vec![
                Term::atom("elixir_v1"),
                Term::Map(vec![(
                    Term::atom("definitions"),
                    Term::list(vec![definition]),
                )]),
                Term::list(vec![]),
            ])
        };
        let disjoint = payload(vec![
            clause(Term::atom("b"), vec![]),
            clause(Term::atom("a"), vec![]),
        ]);
        assert_eq!(
            canonical(disjoint),
            payload(vec![
                clause(Term::atom("a"), vec![]),
                clause(Term::atom("b"), vec![])
            ])
        );
        let guarded = payload(vec![
            clause(Term::atom("b"), vec![Term::atom("true")]),
            clause(Term::atom("a"), vec![]),
        ]);
        assert_eq!(canonical(guarded.clone()), guarded);
        let repeated = payload(vec![
            clause(Term::atom("b"), vec![]),
            clause(Term::atom("b"), vec![]),
        ]);
        assert_eq!(canonical(repeated.clone()), repeated);
    }
}
