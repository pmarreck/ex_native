//! Resolve a chain of list constructors without re-evaluating arguments.
//! A parameter number belongs to one function only. Once an operand is
//! supplied inside a helper, it must not use the caller's local bindings.
use super::super::LoweredFunction;
use super::{ExprKind, FunctionId, Trace, TypedExpr};
use std::collections::BTreeSet;

pub(super) enum Operand<'a> {
    Argument(usize),
    Local(&'a TypedExpr),
}

struct Frame<'a> {
    function: &'a LoweredFunction,
    aliases: Vec<(u32, &'a TypedExpr)>,
    inputs: &'a [TypedExpr],
}

pub(super) struct Append<'a> {
    pub(super) left: &'a TypedExpr,
    pub(super) right: Option<&'a TypedExpr>,
    frames: Vec<Frame<'a>>,
}

impl<'a> Append<'a> {
    pub(super) fn resolve(&self, mut expr: &'a TypedExpr) -> Option<Operand<'a>> {
        let mut slot = None;
        for frame in self.frames.iter().rev() {
            if let Some(index) = slot {
                expr = frame.inputs.get(index)?;
            }
            for (key, value) in frame.aliases.iter().rev() {
                if matches!(expr.kind, ExprKind::Variable(v) if v == *key) {
                    expr = value;
                }
            }
            let ExprKind::Variable(v) = expr.kind else {
                return Some(Operand::Local(expr));
            };
            slot = Some(
                frame
                    .function
                    .params
                    .iter()
                    .position(|(key, _)| *key == v)?,
            );
        }
        slot.map(Operand::Argument)
    }
}

impl<'a> Trace<'a, '_> {
    pub(super) fn append_chain(&self, id: &FunctionId) -> Option<Append<'a>> {
        let mut function = self.functions.get(id)?;
        let mut frames = Vec::new();
        let mut seen = BTreeSet::new();
        let (left, right) = loop {
            let mut body = &function.body;
            let mut aliases = Vec::new();
            // Only a plain assignment preserves the whole value.
            while let ExprKind::Case {
                subjects,
                clauses,
                failure: crate::analysis::MatchFailure::Assignment(_),
                ..
            } = &body.kind
            {
                let ([value], [clause]) = (subjects.as_slice(), clauses.as_slice()) else {
                    return None;
                };
                let [(version, binding)] = clause.bindings.as_slice() else {
                    return None;
                };
                if !clause.checks.is_empty()
                    || !clause.guards.is_empty()
                    || !matches!(&binding.kind, ExprKind::CaseValue { subject: 0, steps } if steps.is_empty())
                {
                    return None;
                }
                aliases.push((*version, value));
                body = &clause.body;
            }
            // A cons expression has an implicit left operand containing
            // the elements before the bar. Resolve those in this frame.
            if let ExprKind::List {
                items,
                tail: Some(_),
            } = &body.kind
                && items.iter().all(|item| item.ty.is_atom())
            {
                frames.push(Frame {
                    function,
                    aliases,
                    inputs: &[],
                });
                break (body, None);
            }
            if let Some(pair) = self.append_operands(body) {
                frames.push(Frame {
                    function,
                    aliases,
                    inputs: &[],
                });
                break (pair.0, Some(pair.1));
            }
            let (target, inputs) = match &body.kind {
                ExprKind::Call(target, inputs)
                | ExprKind::TailCall {
                    target,
                    args: inputs,
                    ..
                } if !inputs.is_empty() && seen.insert(target) => (target, inputs),
                _ => return None,
            };
            frames.push(Frame {
                function,
                aliases,
                inputs,
            });
            function = self.functions.get(target)?;
        };
        Some(Append {
            left,
            right,
            frames,
        })
    }
}
