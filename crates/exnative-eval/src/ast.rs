//! The shapes of expanded code the evaluator reads.

use exnative_syntax::term::{Integer, Term};

/// `{name, meta, args}`.
pub fn triple(term: &Term) -> Option<(&Term, &Term, &Term)> {
    match term {
        Term::Tuple(items) if items.len() == 3 => Some((&items[0], &items[1], &items[2])),
        _ => None,
    }
}

/// A proper list's items.
pub fn list(term: &Term) -> Option<&[Term]> {
    match term {
        Term::List { items, tail: None } => Some(items),
        _ => None,
    }
}

pub fn atom(term: &Term) -> Option<&str> {
    match term {
        Term::Atom(name) => Some(name),
        _ => None,
    }
}

/// The value of `key` in a keyword list, as metadata and options are.
pub fn keyword<'t>(term: &'t Term, key: &str) -> Option<&'t Term> {
    list(term)?.iter().find_map(|item| match item {
        Term::Tuple(pair) if pair.len() == 2 && atom(&pair[0]) == Some(key) => Some(&pair[1]),
        _ => None,
    })
}

/// The version expansion gave a variable, from its metadata.
pub fn version(meta: &Term) -> Option<i64> {
    match keyword(meta, "version")? {
        Term::Integer(Integer::Small(version)) => Some(*version),
        _ => None,
    }
}

/// The head of a `->` clause: its patterns, and its guard after `when`.
pub fn head(left: &[Term]) -> (&[Term], Option<&Term>) {
    if let [when] = left
        && let Some((name, _, args)) = triple(when)
        && atom(name) == Some("when")
        && let Some((guard, patterns)) = list(args).and_then(<[Term]>::split_last)
    {
        return (patterns, Some(guard));
    }
    (left, None)
}

/// A `->` clause's left side and body.
pub fn arrow(clause: &Term) -> Option<(&[Term], &Term)> {
    let (name, _, args) = triple(clause)?;
    if atom(name) != Some("->") {
        return None;
    }
    match list(args)? {
        [left, body] => Some((list(left)?, body)),
        _ => None,
    }
}
