//! Assertion macros quote the expression in the exception. Resolve that
//! literal at compile time, leaving the original AST available to rescue.
use super::{ExprKind, RaisedMessage, Shape, Type, TypedExpr};
use crate::shapes::Shapes;
use exnative_syntax::term::Term;

fn literal(expr: &TypedExpr) -> Option<Term> {
    let terms = |items: &[TypedExpr]| items.iter().map(literal).collect::<Option<Vec<_>>>();
    Some(match &expr.kind {
        ExprKind::Atom(atom) => Term::atom(atom),
        ExprKind::Integer(n) => Term::Integer((*n).into()),
        ExprKind::Binary(bytes) => Term::Binary(bytes.clone()),
        ExprKind::Float(bits) => Term::Float(f64::from_bits(*bits)),
        ExprKind::Tuple(items) => Term::tuple(terms(items)?),
        ExprKind::List { items, tail: None } => Term::list(terms(items)?),
        _ => return None,
    })
}

fn pattern_text(pattern: &Term) -> Option<String> {
    use exnative_expander::quoted::to_string;
    // A receive guard encloses the entire pattern. No parentheses
    // are needed around a comparison on the right of `when`.
    if let Term::Tuple(parts) = pattern
        && let [Term::Atom(op), _, Term::List { items, tail: None }] = parts.as_slice()
        && op == "when"
        && let [pat, guard] = items.as_slice()
    {
        return Some(format!("{} when {}", to_string(pat)?, to_string(guard)?));
    }
    to_string(pattern)
}

pub(super) fn report(
    shapes: &Shapes,
    fields: &[(String, Type)],
    reason: &TypedExpr,
) -> Option<RaisedMessage> {
    let ExprKind::Struct(values) = &reason.kind else {
        return None;
    };
    let field = |key: &str| fields.iter().position(|(name, _)| name == key);
    let value = |index| {
        values
            .iter()
            .find(|(i, _)| *i == index)
            .map(|(_, expr)| expr)
    };
    let message = field("message")?;
    let context = field("context")?;
    let absent =
        |i: usize| shapes.singleton_atom(fields[i].1) == Some("ex_unit_no_meaningful_value");
    if !fields[message].1.is_binary() || !absent(field("doctest")?) {
        return None;
    }
    let Term::Tuple(expr) = literal(value(field("expr")?)?)? else {
        return None;
    };
    let [Term::Atom(name), _, Term::List { items, tail: None }] = expr.as_slice() else {
        return None;
    };
    let [pattern] = items.as_slice() else {
        return None;
    };
    if name == "assert" && shapes.singleton_atom(fields[context].1) == Some("==") {
        let code = exnative_expander::quoted::to_string(pattern)?;
        let left = field("left")?;
        let right = field("right")?;
        let args = field("args")?;
        if absent(left) && absent(right) {
            let argument = if absent(args) {
                None
            } else {
                Some((args, shapes.list_element(fields[args].1)??))
            };
            return Some(RaisedMessage::Predicate {
                message,
                code,
                argument,
            });
        }
        if !absent(left) && !absent(right) && absent(args) {
            return Some(RaisedMessage::Comparison {
                message,
                code,
                left: (left, fields[left].1),
                right: (right, fields[right].1),
            });
        }
        return None;
    }
    let Shape::Tuple(parts) = shapes.get(fields[context].1)? else {
        return None;
    };
    let [tag, _, messages] = parts.as_slice() else {
        return None;
    };
    if !matches!(name.as_str(), "assert_received" | "assert_receive")
        || shapes.singleton_atom(*tag) != Some("mailbox")
    {
        return None;
    }
    Some(RaisedMessage::Mailbox {
        assertion: name.clone(),
        message,
        context,
        item: shapes.list_element(*messages)?,
        pattern: pattern_text(pattern)?,
    })
}
