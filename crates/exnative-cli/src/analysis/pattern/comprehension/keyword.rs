use super::{
    Analyzer, CaseClause, Diagnostic, ExprKind, MatchCheck, MatchFailure, MatchStep, Span, Type,
    TypedExpr,
};
use crate::analysis::Callable;

impl Analyzer<'_> {
    // Rebuilding a pair from two independent unions would let every
    // key name every option, including unrelated strings and integers.
    // Dispatch on the input layout before binding the mapper's pattern.
    pub(super) fn map_keyword_variants(
        &mut self,
        id: &str,
        span: &Span,
        receiver: TypedExpr,
        item: TypedExpr,
        callable: Callable,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let entries = self.shapes.alternatives(&item.ty).to_vec();
        let mut clauses = Vec::with_capacity(entries.len());
        for (member, ty) in entries.into_iter().enumerate() {
            let value = |ty, steps| TypedExpr {
                id: format!("{id}.pair.{member}"),
                span: span.clone(),
                ty,
                kind: ExprKind::CaseValue { subject: 1, steps },
            };
            let pair = value(ty, vec![MatchStep::Variant(member)]);
            let body = self.call_captured(
                &format!("{id}.{member}"),
                span,
                callable.clone(),
                vec![pair],
                None,
            )?;
            clauses.push(CaseClause {
                checks: vec![MatchCheck::Variant {
                    value: value(item.ty, Vec::new()),
                    member,
                    id: member,
                }],
                bindings: Vec::new(),
                guards: Vec::new(),
                body,
            });
        }
        Ok(self.case_expression(
            vec![receiver, item],
            clauses,
            false,
            MatchFailure::Unreachable,
        ))
    }
}
