//! Arithmetic on an operand that may be something other than a number, such
//! as a closure argument that Keyword.get_and_update/3 passes nil for a
//! missing key. Elixir compiles it; BEAM raises ArithmeticError if the
//! operand is not a number when the operation runs, and in a guard the error
//! makes the guard false instead. As the owner decided (2026-12-13, option
//! B), ExNative compiles it the same way and warns at compile time; with
//! --warnings-as-errors the warning fails the compilation.
//!
//! The operation becomes a case over all its operands, which are evaluated in
//! order, as BEAM evaluates them. Each clause narrows the operands to
//! one valid numeric combination and performs the operation. When an operand is
//! not that number, the case fails with ArithmeticError
//! (`MatchFailure::Arithmetic`), whose emission is in emit/case.rs. An operand
//! that is never a number leaves the case no clause: it evaluates the
//! operands and raises. Functions are specialized for each layout of their
//! arguments, so the closure Keyword.get_and_update/3 calls with nil is an
//! instance whose argument is exactly nil. For div and rem only the
//! integer alternative is valid.
//! Other operations specialize separately for integers and floats.

use super::{
    Adapter, Analyzer, CaseClause, ExprKind, FloatOp, MatchCheck, MatchFailure, MatchStep, Program,
    Type, TypedExpr,
};
use crate::analysis::Capability;
use crate::diagnostic::{Diagnostic, Span};
use crate::int_checked::{BinaryOp, Unary};
use std::collections::BTreeSet;

/// How the top-level report names a failed operation, as Elixir's
/// Exception.blame/3 does from BEAM's stack: `nil + 10` with the frame
/// `:erlang.+(nil, 10)`. BEAM compiles `/`, and `+`, `-` and `*` with a float
/// literal operand, to float instructions that raise without that frame, and
/// the report then names no operands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArithmeticBlame {
    /// `left op right`, as for `nil + 10`.
    Infix(&'static str),
    /// `name(left, right)`, as for `div(nil, 2)`.
    Call(&'static str),
    /// `-(value)`.
    Negate,
    /// `value + 0`: BEAM reports unary plus as an addition of zero.
    Plus,
}

impl ArithmeticBlame {
    /// The Erlang function the report's first frame names.
    pub fn function(self) -> &'static str {
        match self {
            Self::Infix(operator) | Self::Call(operator) => operator,
            Self::Negate => "-",
            Self::Plus => "+",
        }
    }
}

pub struct ArithmeticFailure {
    pub blame: Option<ArithmeticBlame>,
    /// The warning, at the first operand that may not be a number, for the
    /// program's own source (see `warnings`).
    pub warning: Diagnostic,
}

/// The operations this lowering covers, which raise ArithmeticError (BEAM's
/// `badarith`) for an operand that is not a number, with the blame of each:
/// the outer None leaves the adapter to its own checks.
fn operation_blame(adapter: Adapter) -> Option<Option<ArithmeticBlame>> {
    Some(match adapter {
        Adapter::IntegerUnary(Unary::Plus) => Some(ArithmeticBlame::Plus),
        Adapter::IntegerUnary(Unary::Negate) => Some(ArithmeticBlame::Negate),
        Adapter::IntegerBinary(BinaryOp::Add) => Some(ArithmeticBlame::Infix("+")),
        Adapter::IntegerBinary(BinaryOp::Subtract) => Some(ArithmeticBlame::Infix("-")),
        Adapter::IntegerBinary(BinaryOp::Multiply) => Some(ArithmeticBlame::Infix("*")),
        Adapter::IntegerBinary(BinaryOp::Divide) => Some(ArithmeticBlame::Call("div")),
        Adapter::IntegerBinary(BinaryOp::Remainder) => Some(ArithmeticBlame::Call("rem")),
        Adapter::FloatBinary(FloatOp::Divide) => None,
        _ => return None,
    })
}

/// The direct form goes through the existing scalar specialization.
/// Otherwise each admissible member yields a clause, with an empty
/// list for an operand that always fails.
pub(super) enum Operand {
    Number,
    Select {
        members: Vec<(usize, Type)>,
        invalid: bool,
    },
}

impl Operand {
    fn choices(&self) -> usize {
        match self {
            Self::Number => 1,
            Self::Select { members, .. } => members.len(),
        }
    }
}

fn requires_integers(adapter: Adapter) -> bool {
    matches!(
        adapter,
        Adapter::IntegerBinary(BinaryOp::Divide | BinaryOp::Remainder)
    )
}

impl Analyzer<'_> {
    pub(super) fn partial_arithmetic_operands(
        &self,
        adapter: Adapter,
        args: &[TypedExpr],
    ) -> Option<Vec<Operand>> {
        operation_blame(adapter)?;
        let integers = requires_integers(adapter);
        let accepts = |ty| matches!(ty, Type::Integer) || (!integers && matches!(ty, Type::Float));
        if args.iter().all(|arg| accepts(arg.ty)) {
            return None;
        }
        Some(
            args.iter()
                .map(|arg| {
                    if accepts(arg.ty) {
                        return Operand::Number;
                    }
                    let alternatives = self.shapes.alternatives(&arg.ty);
                    let members: Vec<_> = alternatives
                        .iter()
                        .copied()
                        .enumerate()
                        .filter(|(_, ty)| accepts(*ty))
                        .collect();
                    Operand::Select {
                        invalid: members.len() != alternatives.len(),
                        members,
                    }
                })
                .collect(),
        )
    }

    pub(super) fn lower_partial_arithmetic(
        &mut self,
        adapter: Adapter,
        args: Vec<TypedExpr>,
        kinds: &[Operand],
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let failure = match kinds
            .iter()
            .position(|kind| matches!(kind, Operand::Select { invalid: true, .. }))
        {
            Some(index) => self.arithmetic_failure(adapter, &args, index),
            None => MatchFailure::Unreachable,
        };
        // At most two numeric layouts per operand and two operands.
        // Bind both arguments once before selecting a scalar operation.
        let count = kinds.iter().map(Operand::choices).product();
        debug_assert!(count <= 4);
        let mut clauses = Vec::with_capacity(count);
        for index in 0..count {
            let mut choice = index;
            let mut checks = Vec::new();
            let mut operands = Vec::with_capacity(args.len());
            for (subject, (arg, kind)) in args.iter().zip(kinds).enumerate() {
                let value = TypedExpr {
                    id: format!("{}.operand.{index}", arg.id),
                    span: arg.span.clone(),
                    ty: arg.ty,
                    kind: ExprKind::CaseValue {
                        subject,
                        steps: Vec::new(),
                    },
                };
                let Operand::Select { members, .. } = kind else {
                    operands.push(value);
                    continue;
                };
                let (member, number) = members[choice % members.len()];
                choice /= members.len();
                let id = checks.len();
                checks.push(MatchCheck::Variant { value, member, id });
                operands.push(TypedExpr {
                    id: format!("{}.number.{index}", arg.id),
                    span: arg.span.clone(),
                    ty: number,
                    kind: ExprKind::CaseValue {
                        subject,
                        steps: vec![MatchStep::Variant(id)],
                    },
                });
            }
            let (ty, kind) = self.lower_adapter(adapter, operands, span)?;
            clauses.push(CaseClause {
                checks,
                bindings: Vec::new(),
                guards: Vec::new(),
                body: TypedExpr {
                    id: format!("{}.arithmetic.{index}", args[0].id),
                    span: span.clone(),
                    ty,
                    kind,
                },
            });
        }
        Ok(self.case_expression(args, clauses, false, failure))
    }

    fn arithmetic_failure(
        &mut self,
        adapter: Adapter,
        args: &[TypedExpr],
        index: usize,
    ) -> MatchFailure {
        let float_literal = args
            .iter()
            .any(|arg| matches!(arg.kind, ExprKind::Float(_)));
        let blame = operation_blame(adapter)
            .expect("a covered arithmetic operation")
            .filter(|_| !float_literal || requires_integers(adapter));
        let name = adapter.name();
        self.record_capability(Capability::PARTIAL_ARITHMETIC, name);
        let expected = if requires_integers(adapter) {
            "an integer"
        } else {
            "a number"
        };
        let mut warning = self.with_path(
            Diagnostic::error(
                "EXN-ARITHMETIC",
                format!(
                    "this argument may not be {expected}, so {name} can raise ArithmeticError here at run time"
                ),
            )
            .at(&args[index].span),
        );
        warning.severity = "warning".into();
        MatchFailure::Arithmetic(Box::new(ArithmeticFailure { blame, warning }))
    }
}

/// The program's arithmetic warnings, one per operation, ordered by source
/// position. Arithmetic in a guard gets none: there BEAM's error makes the
/// guard false, as the guard was written to test.
pub fn warnings(program: &Program) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for function in program.functions.values() {
        collect(&function.body, false, &mut found);
    }
    let mut seen = BTreeSet::new();
    let mut warnings: Vec<Diagnostic> = found
        .into_iter()
        .filter_map(|failure| {
            let span = failure.warning.span.as_ref()?;
            seen.insert((span.file.clone(), span.line, span.column))
                .then(|| copy(&failure.warning))
        })
        .collect();
    warnings.sort_by(|left, right| {
        let position = |warning: &Diagnostic| {
            warning
                .span
                .as_ref()
                .map(|span| (span.file.clone(), span.line, span.column))
        };
        position(left).cmp(&position(right))
    });
    warnings
}

fn collect<'a>(expression: &'a TypedExpr, guard: bool, found: &mut Vec<&'a ArithmeticFailure>) {
    let clauses: &[CaseClause] = match &expression.kind {
        ExprKind::Case {
            clauses, failure, ..
        } => {
            if !guard && let MatchFailure::Arithmetic(failure) = failure {
                found.push(failure);
            }
            clauses.as_slice()
        }
        _ => &[],
    };
    for child in expression.children() {
        let in_guard = guard
            || clauses
                .iter()
                .any(|clause| clause.guards.iter().any(|item| std::ptr::eq(item, child)));
        collect(child, in_guard, found);
    }
}

fn copy(warning: &Diagnostic) -> Diagnostic {
    let mut copy = Diagnostic::error(&warning.code, warning.message.clone());
    copy.severity.clone_from(&warning.severity);
    if let Some(span) = &warning.span {
        copy = copy.at(span);
    }
    copy.path.clone_from(&warning.path);
    copy
}
