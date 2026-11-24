use super::{Analyzer, ExprKind, FunctionId, Type, TypedExpr};
use crate::compare::Comparison;
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shape;
use crate::wire::{BitSegment, Clause, Expr, Pattern, PatternNode};
use std::collections::BTreeMap;

pub struct CaseClause {
    pub checks: Vec<TypedExpr>,
    pub bindings: Vec<(u32, TypedExpr)>,
    pub guard: Option<TypedExpr>,
    pub body: TypedExpr,
}

#[derive(Clone)]
pub enum MatchStep {
    Field(usize),
    Bits {
        offset: usize,
        width: usize,
        little: bool,
        signed: bool,
    },
}

#[derive(Clone)]
struct Subject {
    ty: Type,
    steps: Vec<MatchStep>,
}

impl Subject {
    fn expression(&self, id: &str, span: &Span) -> TypedExpr {
        TypedExpr {
            id: id.to_owned(),
            span: span.clone(),
            ty: self.ty,
            kind: ExprKind::CaseValue(self.steps.clone()),
        }
    }
}

#[derive(Default)]
struct PatternPlan {
    checks: Vec<TypedExpr>,
    bindings: BTreeMap<u32, Subject>,
}

impl Analyzer<'_> {
    pub(super) fn case(
        &mut self,
        subject: &Expr,
        clauses: &[Clause],
        caller: &FunctionId,
        outer: &[(u32, Type)],
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let subject = self.expression(subject, caller, outer)?;
        let root = Subject {
            ty: subject.ty,
            steps: Vec::new(),
        };
        let mut lowered = Vec::new();
        let mut exhaustive = false;
        self.record_capability("ordered-case", "case");
        for clause in clauses {
            let mut plan = PatternPlan::default();
            if !self.pattern(&clause.pattern, &root, &mut plan, caller, outer)? {
                continue;
            }
            let scope: Vec<_> = outer
                .iter()
                .copied()
                .chain(
                    plan.bindings
                        .iter()
                        .map(|(version, subject)| (*version, subject.ty)),
                )
                .collect();
            let guard = clause
                .guard
                .as_ref()
                .map(|guard| self.expression(guard, caller, &scope))
                .transpose()?;
            let body = self.expression(&clause.body, caller, &scope)?;
            exhaustive = plan.checks.is_empty() && guard.is_none();
            let bindings = plan
                .bindings
                .into_iter()
                .map(|(version, subject)| {
                    let id = format!("{}.binding.{version}", body.id);
                    (version, subject.expression(&id, &clause.pattern.span))
                })
                .collect();
            lowered.push(CaseClause {
                checks: plan.checks,
                bindings,
                guard,
                body,
            });
            if exhaustive {
                break;
            }
        }
        let ty = if lowered.is_empty() {
            Type::Atom
        } else {
            self.shapes
                .union(lowered.iter().map(|clause| clause.body.ty))
        };
        Ok((
            ty,
            ExprKind::Case {
                subject: Box::new(subject),
                clauses: lowered,
                exhaustive,
            },
        ))
    }

    fn pattern(
        &mut self,
        pattern: &Pattern,
        subject: &Subject,
        plan: &mut PatternPlan,
        caller: &FunctionId,
        outer: &[(u32, Type)],
    ) -> Result<bool, Diagnostic> {
        let span = &pattern.span;
        match &pattern.node {
            PatternNode::Wildcard => {}
            PatternNode::Variable {
                version: Some(version),
            } => {
                if let Some(previous) = plan.bindings.get(version) {
                    let expected = previous.expression("repeated pattern variable", span);
                    plan.exact(subject, expected, span);
                } else {
                    plan.bindings.insert(*version, subject.clone());
                }
            }
            PatternNode::Pin {
                version: Some(version),
            } => {
                let ty = outer
                    .iter()
                    .find_map(|(key, ty)| (key == version).then_some(*ty))
                    .ok_or_else(|| {
                        self.reject("EXN-PATTERN", "pin requires a visible binding", span)
                    })?;
                let expected = TypedExpr {
                    id: "pinned pattern variable".into(),
                    span: span.clone(),
                    ty,
                    kind: ExprKind::Variable(*version),
                };
                plan.exact(subject, expected, span);
            }
            PatternNode::Literal { value } => {
                let literal = self.expression(value, caller, outer)?;
                if !self.shapes.overlaps(subject.ty, literal.ty) {
                    return Ok(false);
                }
                plan.exact(subject, literal, span);
            }
            PatternNode::Tuple { items } => {
                let Some(Shape::Tuple(fields)) = self.shapes.get(subject.ty) else {
                    if self.shapes.alternatives(&subject.ty).iter().any(|ty| {
                        matches!(self.shapes.get(*ty), Some(Shape::Tuple(fields)) if fields.len() == items.len())
                    }) {
                        return Err(self.reject(
                            "EXN-PATTERN",
                            "tuple patterns currently require a single tuple shape",
                            span,
                        ));
                    }
                    return Ok(false);
                };
                if fields.len() != items.len() {
                    return Ok(false);
                }
                for (index, (item, ty)) in items.iter().zip(fields.clone()).enumerate() {
                    let mut steps = subject.steps.clone();
                    steps.push(MatchStep::Field(index));
                    if !self.pattern(item, &Subject { ty, steps }, plan, caller, outer)? {
                        return Ok(false);
                    }
                }
            }
            PatternNode::Segments { segments } => {
                return self.bit_pattern(segments, span, subject, plan, caller, outer);
            }
            PatternNode::Variable { version: None } | PatternNode::Pin { version: None } => {
                return Err(self.reject(
                    "EXN-PATTERN",
                    "pattern binding has no visible version",
                    span,
                ));
            }
            PatternNode::Unsupported { description } => {
                return Err(self.reject(
                    "EXN-PATTERN",
                    format!("{description} has no native lowering in this milestone"),
                    span,
                ));
            }
        }
        Ok(true)
    }

    fn bit_pattern(
        &mut self,
        segments: &[BitSegment],
        span: &Span,
        subject: &Subject,
        plan: &mut PatternPlan,
        caller: &FunctionId,
        outer: &[(u32, Type)],
    ) -> Result<bool, Diagnostic> {
        let is_bits = |ty| matches!(ty, Type::Binary | Type::Bitstring);
        if !is_bits(subject.ty) {
            if self
                .shapes
                .alternatives(&subject.ty)
                .iter()
                .copied()
                .any(is_bits)
            {
                return Err(self.reject(
                    "EXN-PATTERN",
                    "segment patterns currently require one binary or bitstring type",
                    span,
                ));
            }
            return Ok(false);
        }
        let check_index = plan.checks.len();
        let mut offset: usize = 0;
        for segment in segments {
            let (width, little, signed, field, origin) = match segment {
                BitSegment::Integer {
                    span,
                    width,
                    little,
                    signed,
                    pattern,
                } => (*width, *little, *signed, pattern, span),
                BitSegment::Unsupported { span, description } => {
                    return Err(self.reject(
                        "EXN-PATTERN",
                        format!("{description} has no native lowering in this milestone"),
                        span,
                    ));
                }
            };
            if width > 64 || (width == 64 && !signed) {
                return Err(self.reject(
                    "EXN-PATTERN",
                    "fixed integer segments admit at most 63 unsigned bits or 64 signed bits",
                    origin,
                ));
            }
            let mut steps = subject.steps.clone();
            steps.push(MatchStep::Bits {
                offset,
                width,
                little,
                signed,
            });
            if !self.pattern(
                field,
                &Subject {
                    ty: Type::Integer,
                    steps,
                },
                plan,
                caller,
                outer,
            )? {
                return Ok(false);
            }
            offset = offset.checked_add(width).ok_or_else(|| {
                self.reject(
                    "EXN-PATTERN",
                    "bit segment widths exceed the native size range",
                    origin,
                )
            })?;
        }
        self.record_capability("bit-segments", "binary or bitstring pattern");
        plan.checks.insert(
            check_index,
            TypedExpr {
                id: "bit-pattern-length".into(),
                span: span.clone(),
                ty: Type::Atom,
                kind: ExprKind::BitLengthCheck {
                    value: Box::new(subject.expression("bit-pattern-subject", span)),
                    width: offset,
                },
            },
        );
        Ok(true)
    }
}

impl PatternPlan {
    fn exact(&mut self, subject: &Subject, expected: TypedExpr, span: &Span) {
        let id = expected.id.clone();
        self.checks.push(TypedExpr {
            id: format!("{id}.match"),
            span: span.clone(),
            ty: Type::Atom,
            kind: ExprKind::Compare(
                Comparison::ExactEqual,
                Box::new(subject.expression(&format!("{id}.subject"), span)),
                Box::new(expected),
            ),
        });
    }
}
