//! Local names, global keys and via addresses have distinct storage.
//! Select the actual layout once, before selecting a directory within it.
use super::{Analyzer, Diagnostic, ExprKind, Type, TypedExpr};
use crate::analysis::{CaseClause, MatchCheck, MatchFailure, MatchStep};

impl Analyzer<'_> {
    pub(in crate::analysis) fn dispatch_addresses(
        &mut self,
        address: usize,
        operands: Vec<TypedExpr>,
        mut lower: impl FnMut(&mut Self, Vec<TypedExpr>) -> Result<(Type, ExprKind), Diagnostic>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let name = &operands[address];
        let alternatives = self.shapes.alternatives(&name.ty).to_vec();
        let mut clauses = Vec::with_capacity(alternatives.len());
        for (index, layout) in alternatives.into_iter().enumerate() {
            let subject = |position: usize, ty, steps| TypedExpr {
                id: format!("{}.address.{index}.{position}", name.id),
                span: operands[position].span.clone(),
                ty,
                kind: ExprKind::CaseValue {
                    subject: position,
                    steps,
                },
            };
            let inputs = operands
                .iter()
                .enumerate()
                .map(|(position, input)| {
                    if position == address {
                        subject(position, layout, vec![MatchStep::Variant(index)])
                    } else {
                        subject(position, input.ty, Vec::new())
                    }
                })
                .collect();
            let (ty, kind) = lower(self, inputs)?;
            clauses.push(CaseClause {
                checks: vec![MatchCheck::Variant {
                    value: subject(address, name.ty, Vec::new()),
                    member: index,
                    id: index,
                }],
                bindings: Vec::new(),
                guards: Vec::new(),
                body: TypedExpr {
                    id: format!("{}.address.{index}.body", name.id),
                    span: name.span.clone(),
                    ty,
                    kind,
                },
            });
        }
        Ok(self.case_expression(operands, clauses, true, MatchFailure::Unreachable))
    }
}
