//! Arithmetic on an operand that may be something other than a number, such
//! as a closure argument that Keyword.get_and_update/3 passes nil for a
//! missing key. Elixir compiles it; BEAM raises ArithmeticError if the
//! operand is not a number when the operation runs, and in a guard the error
//! makes the guard false instead. As the owner decided (2026-12-13, option
//! B), ExNative compiles it the same way and warns at compile time; with
//! --warnings-as-errors the warning fails the compilation.
//!
//! The operation becomes a case over all its operands, which are evaluated in
//! order, as BEAM evaluates them. Its one clause narrows each such operand to
//! its numeric alternative and performs the operation. When an operand is
//! not that number, the case fails with ArithmeticError
//! (`MatchFailure::Arithmetic`), whose emission is in emit/case.rs. An operand
//! that is never a number leaves the case no clause: it evaluates the
//! operands and raises. Functions are specialized for each layout of their
//! arguments, so the closure Keyword.get_and_update/3 calls with nil is an
//! instance whose argument is exactly nil. An operand that may be an integer
//! or a float is rejected as before.

use super::{
    Adapter, Analyzer, CaseClause, ExprKind, FloatOp, MatchCheck, MatchFailure, MatchStep, Program,
    Type, TypedExpr,
};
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

/// What an operand of a covered operation may be.
#[derive(Clone, Copy)]
pub(super) enum Operand {
    Number,
    /// A union whose one numeric alternative, an integer or a float, is
    /// this member.
    Narrow(usize, Type),
    /// No layout of the operand is a number.
    Never,
}

impl Analyzer<'_> {
    /// Each operand of an operation this lowering covers, or None when every
    /// operand is a number or one may be either an integer or a float.
    pub(super) fn partial_arithmetic_operands(
        &self,
        adapter: Adapter,
        args: &[TypedExpr],
    ) -> Option<Vec<Operand>> {
        operation_blame(adapter)?;
        let operands = args
            .iter()
            .map(|arg| self.operand(arg.ty))
            .collect::<Option<Vec<_>>>()?;
        operands
            .iter()
            .any(|operand| !matches!(operand, Operand::Number))
            .then_some(operands)
    }

    fn operand(&self, ty: Type) -> Option<Operand> {
        if matches!(ty, Type::Integer | Type::Float) {
            return Some(Operand::Number);
        }
        let mut numbers = self
            .shapes
            .alternatives(&ty)
            .iter()
            .enumerate()
            .filter(|(_, member)| matches!(member, Type::Integer | Type::Float));
        match (numbers.next(), numbers.next()) {
            (None, _) => Some(Operand::Never),
            (Some((member, number)), None) => Some(Operand::Narrow(member, *number)),
            (Some(_), Some(_)) => None,
        }
    }

    pub(super) fn lower_partial_arithmetic(
        &mut self,
        adapter: Adapter,
        args: Vec<TypedExpr>,
        kinds: &[Operand],
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let float_literal = args
            .iter()
            .any(|arg| matches!(arg.kind, ExprKind::Float(_)));
        let blame = operation_blame(adapter)
            .expect("a covered arithmetic operation")
            .filter(|_| !float_literal);
        let mut checks = Vec::new();
        let mut operands = Vec::with_capacity(args.len());
        let mut warned = None;
        for (subject, (arg, kind)) in args.iter().zip(kinds).enumerate() {
            let value = TypedExpr {
                id: format!("{}.operand", arg.id),
                span: arg.span.clone(),
                ty: arg.ty,
                kind: ExprKind::CaseValue {
                    subject,
                    steps: Vec::new(),
                },
            };
            let (member, number) = match *kind {
                Operand::Number => {
                    operands.push(value);
                    continue;
                }
                Operand::Never => {
                    warned.get_or_insert_with(|| arg.span.clone());
                    continue;
                }
                Operand::Narrow(member, number) => (member, number),
            };
            let id = checks.len();
            checks.push(MatchCheck::Variant { value, member, id });
            warned.get_or_insert_with(|| arg.span.clone());
            operands.push(TypedExpr {
                id: format!("{}.number", arg.id),
                span: arg.span.clone(),
                ty: number,
                kind: ExprKind::CaseValue {
                    subject,
                    steps: vec![MatchStep::Variant(id)],
                },
            });
        }
        let name = adapter.name();
        self.record_capability("partial-arithmetic", name);
        let warned = warned.expect("an operand may not be a number");
        let mut warning = self.with_path(
            Diagnostic::error(
                "EXN-ARITHMETIC",
                format!(
                    "this argument may not be a number, so {name} can raise ArithmeticError here at run time"
                ),
            )
            .at(&warned),
        );
        warning.severity = "warning".into();
        // An operand that is never a number leaves no clause to take.
        let clauses = if kinds.iter().any(|kind| matches!(kind, Operand::Never)) {
            Vec::new()
        } else {
            let id = format!("{}.arithmetic", args[0].id);
            let (ty, kind) = self.lower_adapter(adapter, operands, span)?;
            vec![CaseClause {
                checks,
                bindings: Vec::new(),
                guards: Vec::new(),
                body: TypedExpr {
                    id,
                    span: span.clone(),
                    ty,
                    kind,
                },
            }]
        };
        Ok(self.case_expression(
            args,
            clauses,
            false,
            MatchFailure::Arithmetic(Box::new(ArithmeticFailure { blame, warning })),
        ))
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
