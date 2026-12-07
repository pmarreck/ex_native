//! The first difference between two terms, for mismatch reports.

use crate::term::Term;

/// The path to the first differing subterm and both subterms there, or
/// `None` when the terms are equal. Floats compare by their bits.
pub fn first_difference(expected: &Term, actual: &Term) -> Option<(String, Term, Term)> {
    let mut path = String::new();
    walk(expected, actual, &mut path)
}

fn walk(expected: &Term, actual: &Term, path: &mut String) -> Option<(String, Term, Term)> {
    match (expected, actual) {
        (Term::Tuple(left), Term::Tuple(right)) if left.len() == right.len() => {
            children(left, right, path)
        }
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
            if let Some(found) = children(left, right, path) {
                return Some(found);
            }
            match (left_tail, right_tail) {
                (None, None) => None,
                (Some(left), Some(right)) => {
                    let length = path.len();
                    path.push_str(".tail");
                    let found = walk(left, right, path);
                    path.truncate(length);
                    found
                }
                _ => here(path, expected, actual),
            }
        }
        (Term::Float(left), Term::Float(right)) if left.to_bits() == right.to_bits() => None,
        (Term::Float(_), _) | (_, Term::Float(_)) => here(path, expected, actual),
        _ if expected == actual => None,
        _ => here(path, expected, actual),
    }
}

fn children(left: &[Term], right: &[Term], path: &mut String) -> Option<(String, Term, Term)> {
    for (index, (left, right)) in left.iter().zip(right).enumerate() {
        let length = path.len();
        path.push_str(&format!("[{index}]"));
        let found = walk(left, right, path);
        path.truncate(length);
        if found.is_some() {
            return found;
        }
    }
    None
}

fn here(path: &str, expected: &Term, actual: &Term) -> Option<(String, Term, Term)> {
    let at = if path.is_empty() {
        "root".to_owned()
    } else {
        path.to_owned()
    };
    Some((at, expected.clone(), actual.clone()))
}

/// The subterm `up` steps above the end of `path` (as `first_difference`
/// reports it), or `None` when the path does not lead anywhere in `term`.
pub fn ancestor<'a>(term: &'a Term, path: &str, up: usize) -> Option<&'a Term> {
    let mut steps = Vec::new();
    let mut rest = if path == "root" { "" } else { path };
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix(".tail") {
            steps.push(None);
            rest = after;
            continue;
        }
        let (index, after) = rest.strip_prefix('[')?.split_once(']')?;
        steps.push(Some(index.parse::<usize>().ok()?));
        rest = after;
    }
    steps.truncate(steps.len().saturating_sub(up));
    let mut node = term;
    for step in steps {
        node = match (node, step) {
            (Term::Tuple(items), Some(index)) | (Term::List { items, .. }, Some(index)) => {
                items.get(index)?
            }
            (
                Term::List {
                    tail: Some(tail), ..
                },
                None,
            ) => tail,
            _ => return None,
        };
    }
    Some(node)
}

/// A term in Elixir's notation, keyword lists included, for reading reports.
pub fn elixir_like(term: &Term) -> String {
    let mut out = String::new();
    write_term(term, &mut out);
    out
}

fn write_term(term: &Term, out: &mut String) {
    match term {
        Term::Atom(name) => {
            out.push(':');
            out.push_str(name);
        }
        Term::Integer(crate::term::Integer::Small(value)) => out.push_str(&value.to_string()),
        Term::Integer(big) => out.push_str(&format!("{big:?}")),
        Term::Float(value) => out.push_str(&format!("{value:?}")),
        Term::Binary(bytes) => match std::str::from_utf8(bytes) {
            Ok(text) => out.push_str(&format!("{text:?}")),
            Err(_) => out.push_str(&format!("<<{bytes:?}>>")),
        },
        Term::BitBinary { bytes, bits } => out.push_str(&format!("<<{bytes:?}::{bits}>>")),
        Term::Map(pairs) => {
            out.push_str("%{");
            for (index, (key, value)) in pairs.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                write_term(key, out);
                out.push_str(" => ");
                write_term(value, out);
            }
            out.push('}');
        }
        Term::Tuple(items) => {
            out.push('{');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                write_term(item, out);
            }
            out.push('}');
        }
        Term::List { items, tail } => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                match item {
                    Term::Tuple(pair) if pair.len() == 2 && matches!(pair[0], Term::Atom(_)) => {
                        let Term::Atom(key) = &pair[0] else {
                            unreachable!()
                        };
                        out.push_str(key);
                        out.push_str(": ");
                        write_term(&pair[1], out);
                    }
                    _ => write_term(item, out),
                }
            }
            if let Some(tail) = tail {
                out.push_str(" | ");
                write_term(tail, out);
            }
            out.push(']');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walks_up_from_a_reported_path() {
        let term = Term::tuple(vec![
            Term::atom("a"),
            Term::list(vec![
                Term::int(1),
                Term::keywords(vec![("line", Term::int(2))]),
            ]),
        ]);
        assert_eq!(ancestor(&term, "[1][1][0][1]", 0), Some(&Term::int(2)));
        assert_eq!(
            elixir_like(ancestor(&term, "[1][1][0][1]", 2).unwrap()),
            "[line: 2]"
        );
        assert_eq!(ancestor(&term, "root", 0), Some(&term));
        assert_eq!(ancestor(&term, "[5]", 0), None);
    }

    #[test]
    fn finds_the_first_differing_path() {
        let expected = Term::tuple(vec![
            Term::atom("a"),
            Term::list(vec![Term::int(1), Term::int(2)]),
        ]);
        let actual = Term::tuple(vec![
            Term::atom("a"),
            Term::list(vec![Term::int(1), Term::int(3)]),
        ]);
        let (path, left, right) = first_difference(&expected, &actual).unwrap();
        assert_eq!(
            (path.as_str(), left, right),
            ("[1][1]", Term::int(2), Term::int(3))
        );
        assert_eq!(first_difference(&expected, &expected), None);
        assert!(first_difference(&Term::Float(0.0), &Term::Float(-0.0)).is_some());
    }
}
