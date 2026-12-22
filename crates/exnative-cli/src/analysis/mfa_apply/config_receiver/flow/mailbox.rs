//! Preserve local sends as possible sources of a later receive.
//! A different literal tag cannot select this clause. Unknown senders
//! remain possible even when a matching local message was observed.
use super::{ExprKind, MatchCheck, MatchStep, Source, Sources, Trace};
use crate::analysis::Comparison;

fn tag(check: &MatchCheck) -> Option<&str> {
    let MatchCheck::Predicate(expr) = check else {
        return None;
    };
    let ExprKind::Compare(Comparison::ExactEqual, actual, expected) = &expr.kind else {
        return None;
    };
    let ExprKind::CaseValue { subject: 0, steps } = &actual.kind else {
        return None;
    };
    let ExprKind::Atom(name) = &expected.kind else {
        return None;
    };
    let (MatchStep::Field(0), prefix) = steps.split_last()? else {
        return None;
    };
    prefix
        .iter()
        .all(|step| {
            matches!(
                step,
                MatchStep::Variant(_) | MatchStep::Variants(_) | MatchStep::TupleFields(_)
            )
        })
        .then_some(name.as_str())
}

impl Trace<'_, '_> {
    // Distinct payload layouts can reduce a literal tag comparison
    // to a test of the message variant. Only use checks on the root.
    fn accepts_tag(&self, check: &MatchCheck, name: &str) -> bool {
        let root = |e: &super::TypedExpr| {
            matches!(&e.kind,
            ExprKind::CaseValue { subject: 0, steps } if steps.is_empty())
        };
        match check {
            MatchCheck::Variant { value, member, .. } if root(value) => self
                .shapes
                .alternatives(&value.ty)
                .get(*member)
                .is_none_or(|ty| self.shapes.may_have_tuple_tag(value.ty, *ty, name)),
            MatchCheck::Variants { value, members, .. } if root(value) => members
                .iter()
                .any(|(_, ty)| self.shapes.may_have_tuple_tag(value.ty, *ty, name)),
            MatchCheck::TupleFields { value, members, .. } if root(value) => {
                members.iter().any(|(i, _)| {
                    self.shapes
                        .alternatives(&value.ty)
                        .get(*i)
                        .is_none_or(|ty| self.shapes.may_have_tuple_tag(value.ty, *ty, name))
                })
            }
            _ => true,
        }
    }

    pub(super) fn incoming(&self, checks: &[MatchCheck]) -> Sources {
        let selected = checks.iter().find_map(tag);
        let mut origins = Sources::from([Source::Unknown]);
        for (key, values) in &self.sent {
            if key.is_none_or(|name| {
                selected.is_none_or(|tag| tag == name)
                    && checks.iter().all(|check| self.accepts_tag(check, name))
            }) {
                origins.extend(values.iter().cloned());
            }
        }
        origins
    }
}
