//! Recover lookup operands through the bindings used to preserve evaluation order.
use super::{ExprKind, TypedExpr};
pub(super) struct Lookup<'a> {
    pub(super) map: &'a TypedExpr,
    pub(super) key: &'a TypedExpr,
    pub(super) default: Option<&'a TypedExpr>,
}

impl<'a> Lookup<'a> {
    // An effectful argument can be evaluated and bound before the
    // lookup. Only follow a direct use of that exact default binding.
    fn callback(expr: &'a TypedExpr) -> Option<Self> {
        if let ExprKind::Case {
            subjects,
            clauses,
            failure: crate::analysis::MatchFailure::Assignment(_),
            ..
        } = &expr.kind
            && let ([value], [clause]) = (subjects.as_slice(), clauses.as_slice())
            && clause.guards.is_empty()
            && clause.checks.is_empty()
            && let [(bound, input)] = clause.bindings.as_slice()
            && matches!(&input.kind, ExprKind::CaseValue { subject: 0, steps } if steps.is_empty())
            && let ExprKind::MapGet {
                map,
                key,
                default: Some(default),
                ..
            } = &clause.body.kind
            && matches!(default.kind,ExprKind::Variable(v) if v == *bound)
            && matches!(map.kind,ExprKind::Variable(v) if v != *bound)
            && matches!(key.kind, ExprKind::Atom(_))
        {
            return Some(Self {
                map,
                key,
                default: Some(value),
            });
        }
        Self::read(expr)
    }

    pub(super) fn read(expr: &'a TypedExpr) -> Option<Self> {
        match &expr.kind {
            ExprKind::MapGet {
                map, key, default, ..
            } => Some(Self {
                map,
                key,
                default: default.as_deref(),
            }),
            ExprKind::MapGetRequired { map, key, .. } => Some(Self {
                map,
                key,
                default: None,
            }),
            // :maps.get/3 binds all three arguments before swapping key
            // and map. Follow only a direct projection of each subject.
            ExprKind::Case {
                subjects, clauses, ..
            } => {
                let [clause] = clauses.as_slice() else {
                    return None;
                };
                if !clause.checks.is_empty()
                    || !clause.guards.is_empty()
                    || !clause.bindings.is_empty()
                {
                    return None;
                }
                let ExprKind::MapGet {
                    map,
                    key,
                    default: Some(value),
                    ..
                } = &clause.body.kind
                else {
                    return None;
                };
                let input = |arg: &TypedExpr| match &arg.kind {
                    ExprKind::CaseValue { subject, steps } if steps.is_empty() => {
                        subjects.get(*subject)
                    }
                    _ => None,
                };
                Some(Self {
                    map: input(map)?,
                    key: input(key)?,
                    default: Some(input(value)?),
                })
            }
            _ => None,
        }
    }
}

// The caller may ignore the fallback only after proving the key is
// present at startup and in every write. This inspects the lookup only.
// Its operands still execute in the original order, including the default.
pub(in super::super) fn lookup_default(expr: &TypedExpr) -> Option<&TypedExpr> {
    Lookup::callback(expr)?.default
}

pub(in super::super) fn lookup_operands(
    expr: &TypedExpr,
) -> Option<(
    &TypedExpr,
    &TypedExpr,
    crate::analysis::app_env::CallbackFallback,
)> {
    use crate::analysis::app_env::CallbackFallback;
    let read = Lookup::callback(expr)?;
    let fallback = match read.default {
        Some(value) => CallbackFallback::Value(value.ty.canonical_key()),
        None if matches!(expr.kind, ExprKind::MapGetRequired { .. }) => CallbackFallback::Raise,
        None => CallbackFallback::Nil,
    };
    Some((read.map, read.key, fallback))
}
