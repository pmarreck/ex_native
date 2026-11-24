use super::{Analyzer, ExprKind, FunctionId, MatchFailure, PatternPlan, Subject, Type, TypedExpr};
use crate::analysis::ForDomain;
use crate::diagnostic::Diagnostic;
use crate::shapes::Shape;
use crate::wire::{
    BitSegment, Clause, Expr, ForResult, ForStep, Node, NumericBitSize, Pattern, PatternNode,
};

enum ForTerminal<'a> {
    Yield {
        body: &'a Expr,
        unique: bool,
    },
    Reduce {
        origin: &'a Expr,
        ty: Type,
        clauses: &'a [Clause],
    },
}

impl Analyzer<'_> {
    pub(in crate::analysis) fn comprehension(
        &mut self,
        steps: &[ForStep],
        result: &ForResult,
        caller: &FunctionId,
        scope: &[(u32, Type)],
    ) -> Result<(Type, ExprKind), Diagnostic> {
        match result {
            ForResult::List { body, unique } => {
                self.record_capability("for-list", "for");
                let (element, flow) = self.comprehension_steps(
                    steps,
                    &ForTerminal::Yield {
                        body,
                        unique: *unique,
                    },
                    caller,
                    scope,
                )?;
                if *unique {
                    self.record_capability("for-uniq", "for uniq");
                }
                Ok((
                    self.shapes.list(element),
                    ExprKind::ForCollect {
                        body: Box::new(flow),
                        unique: *unique && element.is_some(),
                    },
                ))
            }
            ForResult::Reduce { initial, clauses } => {
                self.record_capability("for-reduce", "for reduce");
                let seed = self.expression(initial, caller, scope)?;
                let (_, body) = self.comprehension_steps(
                    steps,
                    &ForTerminal::Reduce {
                        origin: initial,
                        ty: seed.ty,
                        clauses,
                    },
                    caller,
                    scope,
                )?;
                Ok((
                    seed.ty,
                    ExprKind::ForReduce {
                        initial: Box::new(seed),
                        body: Box::new(body),
                    },
                ))
            }
        }
    }

    fn comprehension_steps(
        &mut self,
        steps: &[ForStep],
        result: &ForTerminal<'_>,
        caller: &FunctionId,
        scope: &[(u32, Type)],
    ) -> Result<(Option<Type>, TypedExpr), Diagnostic> {
        let Some((step, remaining)) = steps.split_first() else {
            return match result {
                ForTerminal::Yield { body, unique } => {
                    let value = self.expression(body, caller, scope)?;
                    if *unique && !self.shapes.has_exact_hash(value.ty) {
                        return Err(self.reject(
                            "EXN-TYPE-UNRESOLVED",
                            "for uniq requires a result with native exact hashing",
                            &value.span,
                        ));
                    }
                    Ok((
                        Some(value.ty),
                        flow(
                            body,
                            ExprKind::ForYield {
                                value: Box::new(value),
                                unique: *unique,
                            },
                        ),
                    ))
                }
                ForTerminal::Reduce {
                    origin,
                    ty,
                    clauses,
                } => Ok((None, self.reduce_step(origin, *ty, clauses, caller, scope)?)),
            };
        };
        match step {
            ForStep::Filter {
                value:
                    assignment @ Expr {
                        node: Node::Assignment { pattern, value },
                        ..
                    },
            } => {
                self.record_capability("pattern-assignment", "comprehension filter");
                let value = self.expression(value, caller, scope)?;
                let subject = Subject {
                    index: 0,
                    ty: value.ty,
                    steps: Vec::new(),
                };
                let mut plan = PatternPlan::default();
                let mut clauses = Vec::new();
                let mut element = None;
                let mut exhaustive = false;
                if self.pattern(pattern, &subject, &mut plan, caller, scope)? {
                    let scope = plan.scope(scope);
                    let (output, body) =
                        self.comprehension_steps(remaining, result, caller, &scope)?;
                    element = output;
                    exhaustive = plan.checks.is_empty();
                    let condition = subject.expression(&assignment.id, &assignment.span);
                    let filtered = flow(
                        assignment,
                        ExprKind::ForFilter {
                            condition: Box::new(condition),
                            body: Box::new(body),
                        },
                    );
                    clauses.push(plan.clause(Vec::new(), filtered));
                }
                let (_, matched) = self.case_expression(
                    vec![value],
                    clauses,
                    exhaustive,
                    MatchFailure::Assignment,
                );
                Ok((element, flow(assignment, matched)))
            }
            ForStep::Filter { value } => {
                let condition = Box::new(self.expression(value, caller, scope)?);
                let (element, body) = self.comprehension_steps(remaining, result, caller, scope)?;
                let filtered = flow(
                    value,
                    ExprKind::ForFilter {
                        condition,
                        body: Box::new(body),
                    },
                );
                Ok((element, filtered))
            }
            ForStep::Generator {
                binary,
                pattern,
                guards,
                value,
            } => {
                let source = self.expression(value, caller, scope)?;
                let (domain, element) = if *binary {
                    self.bit_generator(&source, pattern)?
                } else {
                    self.generator_domain(&source)?
                };
                let Some(ty) = element else {
                    return Ok((None, discard(source)));
                };
                let subject = Subject {
                    index: 0,
                    ty,
                    steps: Vec::new(),
                };
                let mut plan = PatternPlan::default();
                if !self.pattern(pattern, &subject, &mut plan, caller, scope)?
                    || !self.refine_guard(guards, &mut plan)?
                {
                    return Ok((None, discard(source)));
                }
                let scope = plan.scope(scope);
                let guards = self.collection_items(guards, caller, &scope)?;
                let exhaustive = plan.checks.is_empty() && guards.is_empty();
                let (element, body) =
                    self.comprehension_steps(remaining, result, caller, &scope)?;
                let item = TypedExpr {
                    id: format!("{}.item", value.id),
                    span: value.span.clone(),
                    ty,
                    kind: ExprKind::ForItem { bit_frame: *binary },
                };
                let (_, matched) = self.case_expression(
                    vec![item],
                    vec![plan.clause(guards, body)],
                    exhaustive,
                    MatchFailure::Comprehension,
                );
                let body = Box::new(flow(value, matched));
                Ok((
                    element,
                    flow(
                        value,
                        ExprKind::ForLoop {
                            source: Box::new(source),
                            domain,
                            body,
                        },
                    ),
                ))
            }
        }
    }

    fn reduce_step(
        &mut self,
        origin: &Expr,
        ty: Type,
        clauses: &[Clause],
        caller: &FunctionId,
        scope: &[(u32, Type)],
    ) -> Result<TypedExpr, Diagnostic> {
        let accumulator = TypedExpr {
            id: origin.id.clone(),
            span: origin.span.clone(),
            ty,
            kind: ExprKind::ForAccumulator,
        };
        let (output, kind) = self.match_clauses(
            vec![accumulator],
            clauses,
            caller,
            scope,
            MatchFailure::Case,
        )?;
        let output = if matches!(&kind, ExprKind::Case { clauses, .. } if clauses.is_empty()) {
            ty
        } else {
            output
        };
        if !self
            .shapes
            .alternatives(&output)
            .iter()
            .all(|member| self.shapes.alternatives(&ty).contains(member))
        {
            return Err(self.reject(
                "EXN-TYPE-UNRESOLVED",
                "for reduce requires a stable accumulator type",
                &origin.span,
            ));
        }
        let value = TypedExpr {
            id: origin.id.clone(),
            span: origin.span.clone(),
            ty: output,
            kind,
        };
        Ok(flow(
            origin,
            ExprKind::ForUpdate {
                value: Box::new(value),
                destination: ty,
            },
        ))
    }

    fn generator_domain(
        &mut self,
        source: &TypedExpr,
    ) -> Result<(ForDomain, Option<Type>), Diagnostic> {
        if let Some(element) = self.shapes.list_element(source.ty) {
            let domain = if source.ty == Type::BinaryList {
                ForDomain::Arguments
            } else {
                ForDomain::List
            };
            return Ok((domain, element));
        }
        if let Some(Shape::Struct { module, fields }) = self.shapes.get(source.ty)
            && module == "Elixir.Range"
            && let [Some(first), Some(last), Some(step)] = ["first", "last", "step"].map(|field| {
                fields
                    .iter()
                    .position(|(name, ty)| name == field && *ty == Type::Integer)
            })
        {
            self.record_capability("for-range", "range generator");
            return Ok((ForDomain::Range { first, last, step }, Some(Type::Integer)));
        }
        Err(self.reject(
            "EXN-TYPE",
            "comprehension requires a proper list or an integer range",
            &source.span,
        ))
    }

    fn bit_generator(
        &mut self,
        source: &TypedExpr,
        pattern: &Pattern,
    ) -> Result<(ForDomain, Option<Type>), Diagnostic> {
        if !self
            .shapes
            .alternatives(&source.ty)
            .iter()
            .all(|ty| ty.is_bit_sequence())
        {
            return Err(self.reject(
                "EXN-TYPE",
                "binary generator requires a bitstring",
                &source.span,
            ));
        }
        let PatternNode::Segments { segments } = &pattern.node else {
            return Err(self.reject(
                "EXN-INTERNAL",
                "binary generator is missing its segments",
                &pattern.span,
            ));
        };
        let width = segments
            .iter()
            .try_fold(0usize, |total, segment| {
                let width = match segment {
                    BitSegment::Integer {
                        size: NumericBitSize::Fixed { width },
                        ..
                    }
                    | BitSegment::Float {
                        size: NumericBitSize::Fixed { width },
                        ..
                    } => Some(*width),
                    BitSegment::LiteralBinary { hex, .. } => (hex.len() / 2).checked_mul(8),
                    BitSegment::Slice {
                        size:
                            Some(Expr {
                                node: Node::Integer { decimal },
                                ..
                            }),
                        unit,
                        ..
                    } => decimal
                        .parse::<usize>()
                        .ok()
                        .and_then(|size| size.checked_mul(*unit)),
                    _ => None,
                }?;
                total.checked_add(width)
            })
            .filter(|width| *width != 0)
            .ok_or_else(|| {
                self.reject(
                    "EXN-PATTERN",
                    "native binary generators currently require a fixed positive frame width",
                    &pattern.span,
                )
            })?;
        let element = if width % 8 == 0 {
            Type::Binary
        } else {
            Type::Bitstring
        };
        self.record_capability("for-binary", "binary generator");
        Ok((ForDomain::Bits { width }, Some(element)))
    }
}

fn flow(origin: &Expr, kind: ExprKind) -> TypedExpr {
    TypedExpr {
        id: origin.id.clone(),
        span: origin.span.clone(),
        ty: Type::Atom,
        kind,
    }
}

fn discard(value: TypedExpr) -> TypedExpr {
    let id = value.id.clone();
    let span = value.span.clone();
    let nil = TypedExpr {
        id: id.clone(),
        span: span.clone(),
        ty: Type::Atom,
        kind: ExprKind::Atom("nil".into()),
    };
    TypedExpr {
        id,
        span,
        ty: Type::Atom,
        kind: ExprKind::Block(vec![value, nil]),
    }
}
