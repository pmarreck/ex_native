//! Quoted forms, their keyword metadata and the numbers in them, read and
//! built as Elixir's expansion reads and builds them.

use exnative_syntax::diff::elixir_like;
use exnative_syntax::term::{Integer, Term};

/// The items of a proper list.
pub fn list(term: &Term) -> Option<&[Term]> {
    match term {
        Term::List { items, tail: None } => Some(items),
        _ => None,
    }
}

/// The name of an atom.
pub fn atom(term: &Term) -> Option<&str> {
    match term {
        Term::Atom(name) => Some(name),
        _ => None,
    }
}

/// The three elements of a quoted call or variable, `{name, meta, args}`.
pub fn triple(term: &Term) -> Option<(&Term, &Term, &Term)> {
    match term {
        Term::Tuple(items) if items.len() == 3 => Some((&items[0], &items[1], &items[2])),
        _ => None,
    }
}

/// The value of the first `{key, value}` pair in keyword metadata, as
/// `lists:keyfind/3` finds it.
pub fn get<'a>(meta: &'a Term, key: &str) -> Option<&'a Term> {
    list(meta)?.iter().find_map(|item| match item {
        Term::Tuple(pair) if pair.len() == 2 && atom(&pair[0]) == Some(key) => Some(&pair[1]),
        _ => None,
    })
}

/// Whether metadata holds `{key, true}`.
pub fn is_true(meta: &Term, key: &str) -> bool {
    get(meta, key).and_then(atom) == Some("true")
}

/// The metadata with `{key, value}` in front, as `[{Key, Value} | Meta]`.
pub fn prepend(meta: &Term, key: &str, value: Term) -> Term {
    let mut items = vec![Term::tuple(vec![Term::atom(key), value])];
    items.extend(list(meta).unwrap_or_default().iter().cloned());
    Term::list(items)
}

/// The metadata without its first pair for `key`, as `lists:keydelete/3`.
pub fn delete(meta: &Term, key: &str) -> Term {
    let mut items = list(meta).unwrap_or_default().to_vec();
    if let Some(at) = items.iter().position(
        |item| matches!(item, Term::Tuple(pair) if !pair.is_empty() && atom(&pair[0]) == Some(key)),
    ) {
        items.remove(at);
    }
    Term::list(items)
}

/// The line metadata gives, or 0, as `elixir_utils:get_line/1`.
pub fn line(meta: &Term) -> i64 {
    match get(meta, "line") {
        Some(Term::Integer(Integer::Small(line))) => *line,
        _ => 0,
    }
}

/// Keep the actual key of Macro.Env.versioned_vars. Order the supported
/// kinds as Erlang terms, including counters assigned by the caller.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum VarContext {
    Counter(i64),
    Atom(String),
    ModuleCounter(String, i64),
    Other(String),
}

impl VarContext {
    pub fn atom_name(&self) -> Option<&str> {
        match self {
            Self::Atom(name) => Some(name),
            _ => None,
        }
    }
}

/// Macro hygiene sets the counter, otherwise use the variable's context.
pub fn var_context(meta: &Term, kind: &Term) -> VarContext {
    match get(meta, "counter").unwrap_or(kind) {
        Term::Atom(name) => VarContext::Atom(name.clone()),
        Term::Integer(Integer::Small(n)) => VarContext::Counter(*n),
        term @ Term::Tuple(pair) => match pair.as_slice() {
            [Term::Atom(module), Term::Integer(Integer::Small(n))] => {
                VarContext::ModuleCounter(module.clone(), *n)
            }
            _ => VarContext::Other(elixir_like(term)),
        },
        other => VarContext::Other(elixir_like(other)),
    }
}

/// Whether a term is an integer or a float.
pub fn is_number(term: &Term) -> bool {
    matches!(term, Term::Integer(_) | Term::Float(_))
}

/// The negation of a number, as Erlang's unary `-`.
pub fn negate(number: &Term) -> Term {
    match number {
        Term::Integer(integer) => {
            let (negative, magnitude) = integer.sign_and_magnitude();
            Term::Integer(Integer::from_magnitude(!negative, magnitude))
        }
        Term::Float(value) => Term::Float(-value),
        other => other.clone(),
    }
}

/// Whether a term is an atom, a number or a binary, the literals an
/// argument passes through unexpanded.
pub fn is_literal(term: &Term) -> bool {
    matches!(
        term,
        Term::Atom(_) | Term::Integer(_) | Term::Float(_) | Term::Binary(_)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta() -> Term {
        Term::keywords(vec![("line", Term::int(3)), ("column", Term::int(7))])
    }

    #[test]
    fn reads_and_edits_metadata_as_erlang_lists() {
        assert_eq!(line(&meta()), 3);
        assert_eq!(line(&Term::list(vec![])), 0);
        assert_eq!(get(&meta(), "column"), Some(&Term::int(7)));
        assert_eq!(
            prepend(&meta(), "version", Term::int(0)),
            Term::keywords(vec![
                ("version", Term::int(0)),
                ("line", Term::int(3)),
                ("column", Term::int(7))
            ])
        );
        assert_eq!(
            delete(&meta(), "column"),
            Term::keywords(vec![("line", Term::int(3))])
        );
    }

    #[test]
    fn negates_every_integer_and_float() {
        assert_eq!(negate(&Term::int(5)), Term::int(-5));
        assert_eq!(negate(&Term::int(0)), Term::int(0));
        let min = Term::Integer(Integer::Small(i64::MIN));
        assert_eq!(negate(&negate(&min)), min);
        assert!(matches!(negate(&min), Term::Integer(Integer::Big { .. })));
        assert!(
            matches!(negate(&Term::Float(0.0)), Term::Float(value) if value.is_sign_negative())
        );
    }
}
