//! Joining lists preserves the first and last provider of a field.
//! Exclude a candidate only if another operand always supplies its key.
use super::super::sources::{Key, Side};
use super::{ExprKind, FunctionId, Source, Sources, Trace, TypedExpr};
use crate::analysis::mfa_apply::config_receiver::sources::Selection;
use std::collections::BTreeSet;

impl<'a> Trace<'a, '_> {
    pub(super) fn is_concat(&self, id: &FunctionId) -> bool {
        id.module == "ExNative.Native.EnumFinite"
            && self
                .functions
                .get(id)
                .is_some_and(|f| f.native_helper && f.origin.name == "concat")
    }

    pub(super) fn join(&self, parts: &[(&'a TypedExpr, Sources)]) -> Sources {
        let mut result = Sources::new();
        let mut seen = BTreeSet::new();
        for (expr, values) in parts {
            for value in values {
                let Source::Member(
                    Selection {
                        key: Key::Literal(key),
                        ..
                    },
                    _,
                    _,
                    side,
                ) = value
                else {
                    result.insert(value.clone());
                    continue;
                };
                // Concatenation preserves every row, including an entry
                // shadowed by the same key in a different part.
                result.insert(value.clone().on_side(Side::Each));
                if matches!(side, Side::First | Side::Both) && !seen.contains(key) {
                    result.insert(value.clone().on_side(Side::First));
                }
            }
            self.definite(self.literal(expr).unwrap_or(expr), &mut seen);
        }
        seen.clear();
        for (expr, values) in parts.iter().rev() {
            for value in values {
                if let Source::Member(
                    Selection {
                        key: Key::Literal(key),
                        ..
                    },
                    _,
                    _,
                    side,
                ) = value
                    && matches!(side, Side::Last | Side::Both)
                    && !seen.contains(key)
                {
                    result.insert(value.clone().on_side(Side::Last));
                }
            }
            self.definite(self.literal(expr).unwrap_or(expr), &mut seen);
        }
        result
    }

    // A parameter may supply the value. Only literal keys are guaranteed.
    // Follow a single return path and stop at recursion or a branch.
    pub(super) fn definite(&self, mut expr: &'a TypedExpr, keys: &mut BTreeSet<String>) {
        let mut seen = BTreeSet::new();
        loop {
            match &expr.kind {
                ExprKind::List { items, .. } => {
                    for item in items {
                        if let ExprKind::Tuple(fields) = &item.kind
                            && let [key, _] = fields.as_slice()
                            && let ExprKind::Atom(name) = &key.kind
                        {
                            keys.insert(name.clone());
                        }
                    }
                    return;
                }
                ExprKind::Block(items) if !items.is_empty() => expr = items.last().unwrap(),
                ExprKind::Case { clauses, .. } if clauses.len() == 1 => expr = &clauses[0].body,
                ExprKind::Call(id, args)
                    if self.functions.get(id).is_some_and(|f| f.native_keyword_put) =>
                {
                    if let [_, key, _] = args.as_slice()
                        && let ExprKind::Atom(name) = &key.kind
                    {
                        keys.insert(name.clone());
                    }
                    return;
                }
                ExprKind::Call(id, _) if seen.insert(id.clone()) => {
                    let Some(function) = self.functions.get(id) else {
                        return;
                    };
                    expr = &function.body;
                }
                _ => return,
            }
        }
    }
}
