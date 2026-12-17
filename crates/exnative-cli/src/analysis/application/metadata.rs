use super::MetadataQuery;
use crate::analysis::pattern::{CaseClause, MatchCheck, MatchFailure};
use crate::analysis::{Analyzer, ExprKind, Type, TypedExpr};
use crate::compare::Comparison;
use crate::diagnostic::{Diagnostic, Span};
use std::collections::BTreeSet;

impl Analyzer<'_> {
    pub(super) fn runtime_application_metadata(
        &mut self,
        query: MetadataQuery,
        mut arguments: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let candidates: BTreeSet<_> =
            if matches!(query, MetadataQuery::Owner | MetadataQuery::ErlangOwner) {
                self.project
                    .application_specs
                    .iter()
                    .flat_map(|spec| spec.modules.iter().cloned())
                    .collect()
            } else {
                self.project
                    .application_specs
                    .iter()
                    .map(|spec| spec.app.clone())
                    .collect()
            };

        let subject = arguments.remove(0);
        let expression = |suffix: &str, ty, kind| TypedExpr {
            id: format!("{}.metadata.{suffix}", subject.id),
            span: subject.span.clone(),
            ty,
            kind,
        };
        let mut branches = Vec::with_capacity(candidates.len() + 1);
        for candidate in candidates {
            let atom = expression(
                &candidate,
                self.shapes.atom(&candidate),
                ExprKind::Atom(candidate.clone()),
            );
            let key = arguments.iter().map(|argument| {
                let ExprKind::Atom(name) = &argument.kind else {
                    unreachable!("dynamic metadata only accepts a literal key");
                };
                TypedExpr {
                    id: argument.id.clone(),
                    span: argument.span.clone(),
                    ty: self.shapes.atom(name),
                    kind: ExprKind::Atom(name.clone()),
                }
            });
            let bound = std::iter::once(expression(
                &candidate,
                atom.ty,
                ExprKind::Atom(candidate.clone()),
            ))
            .chain(key)
            .collect();
            let (ty, kind) = self.application_metadata(query, bound, span)?;
            let test = ExprKind::Compare(
                Comparison::ExactEqual,
                Box::new(expression(
                    "receiver",
                    Type::ATOM,
                    ExprKind::CaseValue {
                        subject: 0,
                        steps: Vec::new(),
                    },
                )),
                Box::new(atom),
            );
            branches.push(CaseClause {
                checks: vec![MatchCheck::Predicate(expression(
                    "matches",
                    Type::ATOM,
                    test,
                ))],
                bindings: Vec::new(),
                guards: Vec::new(),
                body: expression(&candidate, ty, kind),
            });
        }

        let absent = if query.erlang() { "undefined" } else { "nil" };
        branches.push(CaseClause {
            checks: Vec::new(),
            bindings: Vec::new(),
            guards: Vec::new(),
            body: expression(
                "absent",
                self.shapes.atom(absent),
                ExprKind::Atom(absent.into()),
            ),
        });
        Ok(self.case_expression(vec![subject], branches, true, MatchFailure::Unreachable))
    }
}
