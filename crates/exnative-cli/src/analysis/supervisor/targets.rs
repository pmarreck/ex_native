//! A child specification selects an exact module and function pair. Store that
//! selection with the arguments for all restarts, then dispatch only to
//! pairs that a returning branch constructed.
use super::{
    Analyzer, ChildArguments, ChildId, ChildRestart, ChildShutdown, Diagnostic, ExprKind,
    FunctionId, Span, SupervisorChild, Type, TypedExpr,
};
use crate::analysis::{CaseClause, Comparison, MatchCheck, MatchFailure};
use std::collections::BTreeSet;

impl Analyzer<'_> {
    pub(super) fn module_starts(
        &mut self,
        id: impl Into<ChildId>,
        policy: (ChildRestart, ChildShutdown),
        targets: BTreeSet<(String, String)>,
        arguments: ChildArguments,
        site: &str,
        span: &Span,
    ) -> Result<SupervisorChild, Diagnostic> {
        let arity = arguments.callback().map_or_else(
            || arguments.inputs().len(),
            |(_, positions, _)| positions.len(),
        );
        let project = self.project;
        let target =
            |module: &str, name: &str| FunctionId::new(&project.module_id(module), name, arity);
        if targets.len() == 1 {
            let (module, name) = targets.first().expect("at least one returning branch");
            return self.plan_child(id, policy, target(module, name), arguments, site, span);
        }
        let atom = |label: &str, kind| TypedExpr {
            id: format!("{site}.target.{label}"),
            span: span.clone(),
            ty: Type::ATOM,
            kind,
        };
        let subjects = (0..2)
            .map(|index| {
                atom(
                    &index.to_string(),
                    ExprKind::SupervisorArgument(arity + index),
                )
            })
            .collect();
        let mut clauses = Vec::new();
        for (index, (module, function)) in targets.into_iter().enumerate() {
            let body = self.child_start(
                target(&module, &function),
                &arguments,
                &format!("{site}.target.{index}"),
                span,
            )?;
            let checks = [module, function]
                .into_iter()
                .enumerate()
                .map(|(subject, value)| {
                    let actual = atom(
                        "selected",
                        ExprKind::CaseValue {
                            subject,
                            steps: vec![],
                        },
                    );
                    let expected = atom("expected", ExprKind::Atom(value));
                    MatchCheck::Predicate(atom(
                        "equals",
                        ExprKind::Compare(
                            Comparison::ExactEqual,
                            Box::new(actual),
                            Box::new(expected),
                        ),
                    ))
                })
                .collect();
            clauses.push(CaseClause {
                checks,
                bindings: vec![],
                guards: vec![],
                body,
            });
        }
        let (ty, kind) = self.case_expression(subjects, clauses, true, MatchFailure::Unreachable);
        Ok(SupervisorChild {
            id: id.into(),
            restart: policy.0,
            shutdown: policy.1,
            arguments,
            start: TypedExpr {
                id: format!("{site}.start"),
                span: span.clone(),
                ty,
                kind,
            },
        })
    }
}
