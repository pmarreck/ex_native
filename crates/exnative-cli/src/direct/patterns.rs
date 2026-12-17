//! Translate expanded patterns, preserving the expander's variable versions.
use super::{References, expression, location, tuple, variable};
use crate::diagnostic::Span;
use crate::wire::{Clause, Pattern, PatternNode};
use exnative_expander::meta::{atom, list, triple};
use exnative_syntax::term::Term;

pub(super) fn pattern(
    term: &Term,
    id: String,
    origin: &Span,
    refs: &mut References,
) -> Result<Pattern, String> {
    let span = triple(term).map_or_else(|| origin.clone(), |(_, meta, _)| location(meta, origin));
    let node = if let Some(version) = variable(term) {
        PatternNode::Variable {
            version: Some(version),
        }
    } else if matches!(term, Term::Atom(_) | Term::Integer(_) | Term::Binary(_)) {
        PatternNode::Literal {
            value: expression(term, id, &span, refs)?,
        }
    } else if let Some((Term::Atom(name), _, args)) = triple(term) {
        match (name.as_str(), list(args)) {
            ("_", None) => PatternNode::Wildcard,
            ("^", Some([var])) => PatternNode::Pin {
                version: Some(variable(var).ok_or("invalid pinned variable")?),
            },
            ("{}", Some(parts)) => PatternNode::Tuple {
                items: patterns(parts, &id, &span, refs)?,
            },
            ("=", Some([a, b])) => PatternNode::Alias {
                left: Box::new(pattern(a, format!("{id}.left"), &span, refs)?),
                right: Box::new(pattern(b, format!("{id}.right"), &span, refs)?),
            },
            _ => return Err(format!("{id}: unsupported {name} pattern")),
        }
    } else if tuple(term).len() == 2 {
        PatternNode::Tuple {
            items: patterns(tuple(term), &id, &span, refs)?,
        }
    } else {
        return Err(format!("{id}: unsupported pattern"));
    };
    Ok(Pattern { span, node })
}

fn patterns(
    items: &[Term],
    id: &str,
    span: &Span,
    refs: &mut References,
) -> Result<Vec<Pattern>, String> {
    items
        .iter()
        .enumerate()
        .map(|(i, t)| pattern(t, format!("{id}.{i}"), span, refs))
        .collect()
}

pub(super) fn cases(
    forms: &[Term],
    id: &str,
    span: &Span,
    refs: &mut References,
) -> Result<Vec<Clause>, String> {
    let mut clauses = Vec::new();
    for (index, form) in forms.iter().enumerate() {
        let Some((arrow, meta, args)) = triple(form) else {
            return Err("invalid case clause".into());
        };
        let Some([heads, body]) = list(args) else {
            return Err("invalid case body".into());
        };
        let Some([head]) = list(heads) else {
            return Err("invalid case pattern".into());
        };
        if atom(arrow) != Some("->") {
            return Err("invalid clause".into());
        }
        let id = format!("{id}.clause.{index}");
        let origin = location(meta, span);
        let (subject, guards) = match triple(head) {
            Some((Term::Atom(name), _, arguments)) if name == "when" => {
                let Some([p, guard]) = list(arguments) else {
                    return Err("invalid case guard".into());
                };
                (
                    p,
                    vec![expression(guard, format!("{id}.guard.0"), &origin, refs)?],
                )
            }
            _ => (head, vec![]),
        };
        clauses.push(Clause {
            patterns: vec![pattern(subject, format!("{id}.pattern.0"), &origin, refs)?],
            guards,
            body: expression(body, format!("{id}.body"), &origin, refs)?,
            head: None,
        });
    }
    Ok(clauses)
}
