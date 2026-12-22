//! A map or keyword lookup can join an atom receiver with unrelated
//! value types. Evaluate all operands before testing the receiver, so
//! even the badarg path preserves argument effects and exceptions.
use super::{Analyzer, CaseClause, ExprKind, MatchCheck, MatchStep, Shape, Span, Type, TypedExpr};
use crate::analysis::BifArgumentDetails;
use crate::diagnostic::Diagnostic;

impl Analyzer<'_> {
    pub(super) fn apply_mixed_module(
        &mut self,
        module: TypedExpr,
        function: TypedExpr,
        name: &str,
        arguments: Vec<TypedExpr>,
        index: usize,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let Some(Shape::Union(members)) = self.shapes.get(module.ty) else {
            unreachable!()
        };
        let receiver = members[index];
        let operands: Vec<_> = [module, function].into_iter().chain(arguments).collect();
        let project = |subject: usize| TypedExpr {
            id: format!("{}.apply_input", operands[subject].id),
            span: operands[subject].span.clone(),
            ty: operands[subject].ty,
            kind: ExprKind::CaseValue {
                subject,
                steps: Vec::new(),
            },
        };
        let atom = TypedExpr {
            ty: receiver,
            kind: ExprKind::CaseValue {
                subject: 0,
                steps: vec![MatchStep::Variant(0)],
            },
            ..project(0)
        };
        let args = (2..operands.len()).map(project).collect();
        let (ty, kind) = self.apply_runtime_module(atom, project(1), name, args, span)?;
        let dispatch = CaseClause {
            checks: vec![MatchCheck::Variant {
                value: project(0),
                member: index,
                id: 0,
            }],
            bindings: Vec::new(),
            guards: Vec::new(),
            body: TypedExpr {
                id: format!("{}.apply_atom", operands[0].id),
                span: span.clone(),
                ty,
                kind,
            },
        };
        let invalid = CaseClause {
            checks: Vec::new(),
            bindings: Vec::new(),
            guards: Vec::new(),
            body: TypedExpr {
                id: format!("{}.apply_badarg", operands[0].id),
                span: span.clone(),
                ty: Type::ATOM,
                kind: ExprKind::BifArgumentError {
                    details: BifArgumentDetails::InvalidModule(
                        Box::new(project(0)),
                        name.into(),
                        operands.len() - 2,
                    ),
                    origin: self.source_origin(),
                },
            },
        };
        Ok(self.module_dispatch(operands, vec![dispatch, invalid]))
    }
}
