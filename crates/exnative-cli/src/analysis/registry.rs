use super::{Analyzer, ExprKind, TypedExpr};
use crate::diagnostic::Diagnostic;

impl Analyzer<'_> {
    pub(super) fn registry_dispatcher(&self, dispatcher: &TypedExpr) -> Result<(), Diagnostic> {
        if self
            .shapes
            .alternatives(&dispatcher.ty)
            .iter()
            .all(|&member| self.shapes.function_arity(member) == Some(1))
        {
            return Ok(());
        }
        Err(self.reject(
            "EXN-REGISTRY-UNSUPPORTED",
            "native Registry dispatch requires an arity-one function",
            &dispatcher.span,
        ))
    }

    pub(super) fn registry_options(&self, options: &TypedExpr) -> Result<(), Diagnostic> {
        let unsupported = || {
            self.reject(
                "EXN-REGISTRY-UNSUPPORTED",
                "native Registry startup needs literal options with unique keys, a name, and optional partitions or metadata",
                &options.span,
            )
        };
        let ExprKind::List { items, tail: None } = &options.kind else {
            return Err(unsupported());
        };
        let mut unique = None;
        for item in items {
            let ExprKind::Tuple(fields) = &item.kind else {
                return Err(unsupported());
            };
            let [key, value] = fields.as_slice() else {
                return Err(unsupported());
            };
            let ExprKind::Atom(key) = &key.kind else {
                return Err(unsupported());
            };
            match key.as_str() {
                "keys" => {
                    unique.get_or_insert_with(
                        || matches!(&value.kind, ExprKind::Atom(kind) if kind == "unique"),
                    );
                }
                "name" | "partitions" => (),
                "meta" if registry_metadata(value) => (),
                _ => return Err(unsupported()),
            }
        }
        (unique == Some(true)).then_some(()).ok_or_else(unsupported)
    }
}

fn registry_metadata(value: &TypedExpr) -> bool {
    let ExprKind::List { items, tail: None } = &value.kind else {
        return false;
    };
    items.iter().all(|item| {
        matches!(&item.kind, ExprKind::Tuple(fields)
            if matches!(fields.as_slice(), [key, _]
                if matches!(key.kind, ExprKind::Atom(_))))
    })
}
