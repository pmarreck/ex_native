//! Lower bounded key selection into the same typed reads as literal keys.
//! Values stored in the configuration remain ordinary atoms unless the
//! resulting expression reaches a module operand.
use super::{
    Analyzer, CaseClause, Diagnostic, EnvOp, ExprKind, MatchFailure, Span, Type, TypedExpr,
};
use crate::analysis::{Comparison, MatchCheck};
use std::collections::BTreeSet;

impl Analyzer<'_> {
    pub(in crate::analysis) fn read_key_choices(
        &self,
        expr: &TypedExpr,
    ) -> Option<BTreeSet<String>> {
        if !expr.ty.is_atom() {
            return None;
        }
        match &expr.kind {
            ExprKind::Atom(atom) => Some(BTreeSet::from([atom.clone()])),
            ExprKind::Variable(version) => self
                .env
                .read_keys
                .get(&(self.stack.len(), *version))
                .cloned(),
            ExprKind::Block(items) => self.read_key_choices(items.last()?),
            ExprKind::Case { clauses, .. } => {
                let mut keys = BTreeSet::new();
                for clause in clauses {
                    if !clause.body.diverges() {
                        keys.extend(self.read_key_choices(&clause.body)?);
                    }
                }
                (!keys.is_empty()).then_some(keys)
            }
            _ => None,
        }
    }

    pub(super) fn selected_environment_read(
        &mut self,
        op: EnvOp,
        args: Vec<TypedExpr>,
        apps: BTreeSet<String>,
        keys: Vec<Option<String>>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        // All operands, including the eager default, become case subjects
        // exactly once in source order. Use projections inside each arm.
        let input = |subject: usize| TypedExpr {
            id: format!("{}.read.{subject}", args[subject].id),
            span: args[subject].span.clone(),
            ty: args[subject].ty,
            kind: ExprKind::CaseValue {
                subject,
                steps: Vec::new(),
            },
        };
        let shared = matches!((&args[0].kind, args.get(1).map(|arg| &arg.kind)),
            (ExprKind::Variable(a), Some(ExprKind::Variable(b))) if a == b);
        let mut clauses = Vec::new();
        for app in &apps {
            for key in &keys {
                if shared && key.as_ref() != Some(app) {
                    continue;
                }
                let index = clauses.len();
                let mut checks = Vec::new();
                let mut literal = Vec::with_capacity(args.len());
                for (subject, name) in std::iter::once(app).chain(key).enumerate() {
                    let atom = |tag: &str| TypedExpr {
                        id: format!("{}.read.{index}.{tag}", args[subject].id),
                        span: args[subject].span.clone(),
                        ty: Type::ATOM,
                        kind: ExprKind::Atom(name.clone()),
                    };
                    if !matches!(args[subject].kind, ExprKind::Atom(_)) {
                        checks.push(MatchCheck::Predicate(TypedExpr {
                            id: format!("{}.read.{index}.matches", args[subject].id),
                            span: args[subject].span.clone(),
                            ty: Type::ATOM,
                            kind: ExprKind::Compare(
                                Comparison::ExactEqual,
                                Box::new(input(subject)),
                                Box::new(atom("expected")),
                            ),
                        }));
                    }
                    literal.push(atom("literal"));
                }
                if args.len() == 3 {
                    literal.push(input(2));
                }
                let (ty, kind) = self.lower_application_env(op, literal, span)?;
                clauses.push(CaseClause {
                    checks,
                    bindings: Vec::new(),
                    guards: Vec::new(),
                    body: TypedExpr {
                        id: format!("{}.read.{index}.result", args[0].id),
                        span: span.clone(),
                        ty,
                        kind,
                    },
                });
            }
        }
        Ok(self.case_expression(args, clauses, true, MatchFailure::Unreachable))
    }
}
