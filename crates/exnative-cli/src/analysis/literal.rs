//! Copy a pure literal without duplicating any runtime evaluation.
use super::{ExprKind, TypedExpr};

pub(super) fn copy_option_literal(value: &TypedExpr) -> Option<TypedExpr> {
    let kind = match &value.kind {
        ExprKind::Atom(atom) => ExprKind::Atom(atom.clone()),
        ExprKind::Binary(bytes) => ExprKind::Binary(bytes.clone()),
        ExprKind::Integer(number) => ExprKind::Integer(*number),
        ExprKind::Tuple(fields) => ExprKind::Tuple(
            fields
                .iter()
                .map(copy_option_literal)
                .collect::<Option<_>>()?,
        ),
        ExprKind::List { items, tail: None } => ExprKind::List {
            items: items
                .iter()
                .map(copy_option_literal)
                .collect::<Option<_>>()?,
            tail: None,
        },
        _ => return None,
    };
    Some(TypedExpr {
        id: value.id.clone(),
        span: value.span.clone(),
        ty: value.ty,
        kind,
    })
}
