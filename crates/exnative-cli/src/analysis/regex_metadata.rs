use super::pattern::{CaseClause, MatchCheck, MatchFailure, MatchStep};
use super::{Analyzer, BifArgumentDetails, Comparison, ExprKind, Type, TypedExpr};
use crate::diagnostic::Span;
use crate::type_predicate::TypePredicate;

impl Analyzer<'_> {
    pub(super) fn import_regex_pattern(
        &mut self,
        pattern: TypedExpr,
        span: &Span,
    ) -> (Type, ExprKind) {
        let program = self.shapes.regex_program();
        let typed = |id, ty, kind| TypedExpr {
            id: format!("{}.import.{id}", pattern.id),
            span: span.clone(),
            ty,
            kind,
        };
        let subject = |ty, steps| typed("operand", ty, ExprKind::CaseValue { subject: 0, steps });
        let origin = self.source_origin();
        let badarg = || {
            typed(
                "badarg",
                Type::Atom,
                ExprKind::BifArgumentError {
                    details: BifArgumentDetails::Literal(
                        "  * 1st argument: not an exported regular expression\n".into(),
                    ),
                    origin: origin.clone(),
                },
            )
        };
        let clause = |checks, body| CaseClause {
            checks,
            bindings: Vec::new(),
            guards: Vec::new(),
            body,
        };
        let mut clauses = Vec::new();
        if let Some(member) = self
            .shapes
            .alternatives(&pattern.ty)
            .iter()
            .position(|&ty| ty == program)
        {
            let (variants, steps) = if pattern.ty == program {
                (None, Vec::new())
            } else {
                (Some(member), vec![MatchStep::Variant(0)])
            };
            let checks = || {
                variants
                    .map(|member| MatchCheck::Variant {
                        value: subject(pattern.ty, Vec::new()),
                        member,
                        id: 0,
                    })
                    .into_iter()
                    .collect::<Vec<_>>()
            };
            let mut loaded_checks = checks();
            loaded_checks.push(MatchCheck::Predicate(typed(
                "loaded",
                Type::Atom,
                ExprKind::RegexProgramLoaded(Box::new(subject(program, steps.clone()))),
            )));
            clauses.push(clause(loaded_checks, badarg()));
            clauses.push(clause(
                checks(),
                typed(
                    "result",
                    program,
                    ExprKind::RegexProgramImport(Box::new(subject(program, steps))),
                ),
            ));
        }
        clauses.push(clause(Vec::new(), badarg()));
        self.case_expression(vec![pattern], clauses, true, MatchFailure::Unreachable)
    }

    pub(super) fn inspect_regex_pattern(
        &mut self,
        pattern: TypedExpr,
        item: TypedExpr,
        span: &Span,
    ) -> (Type, ExprKind) {
        let program = self.shapes.regex_program();
        let value = |id: &str, ty, kind| TypedExpr {
            id: format!("{}.inspect.{id}", pattern.id),
            span: span.clone(),
            ty,
            kind,
        };
        let subject = |index, ty, steps| {
            value(
                "subject",
                ty,
                ExprKind::CaseValue {
                    subject: index,
                    steps,
                },
            )
        };
        let namelist = || value("namelist", Type::Atom, ExprKind::Atom("namelist".into()));
        let origin = self.source_origin();
        let badarg = |details: &str| {
            value(
                "badarg",
                Type::Atom,
                ExprKind::BifArgumentError {
                    details: BifArgumentDetails::Literal(details.into()),
                    origin: origin.clone(),
                },
            )
        };
        let clause = |checks, body| CaseClause {
            checks,
            bindings: Vec::new(),
            guards: Vec::new(),
            body,
        };

        let mut clauses = Vec::new();
        if let Some(member) = self
            .shapes
            .alternatives(&pattern.ty)
            .iter()
            .position(|&ty| ty == program)
        {
            let compiled = || {
                let steps = if pattern.ty == program {
                    Vec::new()
                } else {
                    vec![MatchStep::Variant(0)]
                };
                subject(0, program, steps)
            };
            let pattern_checks = || {
                let mut checks = Vec::new();
                if pattern.ty != program {
                    checks.push(MatchCheck::Variant {
                        value: subject(0, pattern.ty, Vec::new()),
                        member,
                        id: 0,
                    });
                }
                checks.push(MatchCheck::Predicate(value(
                    "locally_compiled",
                    Type::Atom,
                    ExprKind::RegexProgramLoaded(Box::new(compiled())),
                )));
                checks
            };
            if self.shapes.overlaps(item.ty, Type::Atom) {
                let list = self.shapes.list(Some(Type::Binary));
                let names = value("names", list, ExprKind::RegexNames(Box::new(compiled())));
                let mut checks = pattern_checks();
                checks.push(MatchCheck::Predicate(value(
                    "valid_item",
                    Type::Atom,
                    ExprKind::Compare(
                        Comparison::ExactEqual,
                        Box::new(subject(1, item.ty, Vec::new())),
                        Box::new(namelist()),
                    ),
                )));
                let result = self.shapes.tagged_tuple(vec![Type::Atom, list], "namelist");
                clauses.push(clause(
                    checks,
                    value("result", result, ExprKind::Tuple(vec![namelist(), names])),
                ));
            }
            clauses.push(clause(
                pattern_checks(),
                badarg("  * 2nd argument: not a valid item\n"),
            ));
        }
        const PATTERN_ERROR: &str = "  * 1st argument: not a compiled regular expression\n";
        if self.shapes.overlaps(item.ty, Type::Atom) {
            let checks = if item.ty == Type::Atom {
                Vec::new()
            } else {
                vec![MatchCheck::Predicate(value(
                    "atom_item",
                    Type::Atom,
                    ExprKind::TypePredicate(
                        TypePredicate::Atom,
                        Box::new(subject(1, item.ty, Vec::new())),
                    ),
                ))]
            };
            clauses.push(clause(checks, badarg(PATTERN_ERROR)));
        }
        if item.ty != Type::Atom {
            clauses.push(clause(
                Vec::new(),
                badarg(concat!(
                    "  * 1st argument: not a compiled regular expression\n",
                    "  * 2nd argument: not a valid item\n"
                )),
            ));
        }
        self.case_expression(
            vec![pattern, item],
            clauses,
            true,
            MatchFailure::Unreachable,
        )
    }
}
