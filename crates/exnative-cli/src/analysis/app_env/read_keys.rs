//! Lower bounded key selection into the same typed reads as literal keys.
//! Values stored in the configuration remain ordinary atoms unless the
//! resulting expression reaches a module operand.
use super::{
    Analyzer, CaseClause, Diagnostic, EnvOp, ExprKind, MatchFailure, Span, Type, TypedExpr,
};
use crate::analysis::{Comparison, FunctionId, MatchCheck};
use std::collections::{BTreeMap, BTreeSet};

// Keep symbolic parameter positions until the caller is known. Two calls to
// the same identity function need not refer to the same configuration cell.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Atom(String),
    Parameter(usize),
}

type Keys = BTreeSet<Key>;

#[derive(Default)]
struct Returns {
    functions: BTreeMap<FunctionId, Option<Keys>>,
}

impl Returns {
    fn call(&mut self, analyzer: &Analyzer<'_>, id: &FunctionId) -> Option<Keys> {
        if let Some(result) = self.functions.get(id) {
            return result.clone();
        }
        // A cycle or an incomplete body cannot establish a finite set.
        self.functions.insert(id.clone(), None);
        let function = analyzer.lowered.get(id)?;
        let params = function
            .params
            .iter()
            .enumerate()
            .map(|(index, (version, _))| (*version, Keys::from([Key::Parameter(index)])))
            .collect();
        let result = self.expression(analyzer, &function.body, &params)?;
        self.functions.insert(id.clone(), Some(result.clone()));
        Some(result)
    }

    fn expression(
        &mut self,
        analyzer: &Analyzer<'_>,
        value: &TypedExpr,
        vars: &BTreeMap<u32, Keys>,
    ) -> Option<Keys> {
        if !value.ty.is_atom() {
            return None;
        }
        match &value.kind {
            ExprKind::Atom(atom) => Some(Keys::from([Key::Atom(atom.clone())])),
            ExprKind::Variable(version) => vars.get(version).cloned(),
            ExprKind::Block(items) => self.expression(analyzer, items.last()?, vars),
            ExprKind::Call(id, args) => {
                let mut result = Keys::new();
                for key in self.call(analyzer, id)? {
                    match key {
                        Key::Atom(_) => {
                            result.insert(key);
                        }
                        Key::Parameter(index) => {
                            result.extend(self.expression(analyzer, args.get(index)?, vars)?)
                        }
                    }
                }
                Some(result)
            }
            ExprKind::Case {
                subjects, clauses, ..
            } => {
                let mut result = Keys::new();
                for clause in clauses {
                    if clause.body.diverges() {
                        continue;
                    }
                    let mut local = vars.clone();
                    for (version, binding) in &clause.bindings {
                        local.remove(version);
                        if let ExprKind::CaseValue { subject, steps } = &binding.kind
                            && steps.is_empty()
                            && let Some(values) =
                                self.expression(analyzer, subjects.get(*subject)?, vars)
                        {
                            local.insert(*version, values);
                        }
                    }
                    result.extend(self.expression(analyzer, &clause.body, &local)?);
                }
                (!result.is_empty()).then_some(result)
            }
            _ => None,
        }
    }
}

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
                .cloned()
                .or_else(|| self.parameter_keys(*version)),
            ExprKind::Block(items) => self.read_key_choices(items.last()?),
            ExprKind::Call(id, args) => {
                let mut keys = BTreeSet::new();
                for key in Returns::default().call(self, id)? {
                    match key {
                        Key::Atom(atom) => {
                            keys.insert(atom);
                        }
                        Key::Parameter(index) => {
                            keys.extend(self.read_key_choices(args.get(index)?)?)
                        }
                    }
                }
                Some(keys)
            }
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
            (ExprKind::Variable(a), Some(ExprKind::Variable(b))) if self.shared_read_source(*a, *b));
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
                    let mut atom = |tag: &str| TypedExpr {
                        id: format!("{}.read.{index}.{tag}", args[subject].id),
                        span: args[subject].span.clone(),
                        ty: self.shapes.atom(name),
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
