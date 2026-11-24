use super::{Analyzer, ExprKind, FunctionId, MatchFailure, PatternPlan, Subject, Type, TypedExpr};
use crate::diagnostic::Diagnostic;
use crate::wire::{Clause, Expr, WithStep};

struct With<'a> {
    success: &'a Expr,
    otherwise: Option<&'a [Clause]>,
    caller: &'a FunctionId,
    outer: &'a [(u32, Type)],
}

impl Analyzer<'_> {
    pub(in crate::analysis) fn with_expression(
        &mut self,
        steps: &[WithStep],
        success: &Expr,
        otherwise: Option<&[Clause]>,
        caller: &FunctionId,
        outer: &[(u32, Type)],
    ) -> Result<(Type, ExprKind), Diagnostic> {
        self.record_capability("with", "with");
        let context = With {
            success,
            otherwise,
            caller,
            outer,
        };
        let body = self.with_steps(steps, &context, outer)?;
        Ok((body.ty, body.kind))
    }

    fn with_steps(
        &mut self,
        steps: &[WithStep],
        context: &With<'_>,
        scope: &[(u32, Type)],
    ) -> Result<TypedExpr, Diagnostic> {
        let Some((step, remaining)) = steps.split_first() else {
            return self.expression(context.success, context.caller, scope);
        };
        let (pattern, guards, rhs, generator) = match step {
            WithStep::Generator {
                pattern,
                guards,
                value,
            } => (pattern, guards.as_slice(), value, true),
            WithStep::Assignment { pattern, value } => (pattern, &[][..], value, false),
            WithStep::Effect { value } => {
                let effect = self.expression(value, context.caller, scope)?;
                let next = self.with_steps(remaining, context, scope)?;
                return Ok(TypedExpr {
                    id: value.id.clone(),
                    span: value.span.clone(),
                    ty: next.ty,
                    kind: ExprKind::Block(vec![effect, next]),
                });
            }
        };
        let value = self.expression(rhs, context.caller, scope)?;
        let subject = Subject {
            index: 0,
            ty: value.ty,
            steps: Vec::new(),
        };
        let mut plan = PatternPlan::default();
        let mut clauses = Vec::new();
        let mut exhaustive = false;
        if self.pattern(pattern, &subject, &mut plan, context.caller, scope)?
            && self.refine_guard(guards, &mut plan)?
        {
            let scope = plan.scope(scope);
            let guards = self.collection_items(guards, context.caller, &scope)?;
            exhaustive = plan.checks.is_empty() && guards.is_empty();
            let next = self.with_steps(remaining, context, &scope)?;
            clauses.push(plan.clause(guards, next));
        }
        if generator && !exhaustive {
            let failed = subject.expression(&format!("{}.failed", rhs.id), &rhs.span);
            let result = if let Some(otherwise) = context.otherwise {
                let (ty, kind) = self.match_clauses(
                    vec![failed],
                    otherwise,
                    context.caller,
                    context.outer,
                    MatchFailure::WithElse,
                )?;
                TypedExpr {
                    id: format!("{}.else", rhs.id),
                    span: rhs.span.clone(),
                    ty,
                    kind,
                }
            } else {
                failed
            };
            clauses.push(PatternPlan::default().clause(Vec::new(), result));
            exhaustive = true;
        }
        let failure = if generator {
            MatchFailure::WithElse
        } else {
            MatchFailure::Assignment
        };
        let (ty, kind) = self.case_expression(vec![value], clauses, exhaustive, failure);
        Ok(TypedExpr {
            id: format!("{}.match", rhs.id),
            span: rhs.span.clone(),
            ty,
            kind,
        })
    }
}
