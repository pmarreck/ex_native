//! The ArithmeticError of arithmetic on an operand that was not a number
//! (analysis/partial_arithmetic.rs). In a native program's top-level report
//! the error names the operation and its first frame, as Elixir's
//! Exception.blame/3 does from BEAM's stack, for the operations BEAM blames:
//! `bad argument in arithmetic expression: nil + 10` and `:erlang.+(nil, 10)`.
//! Elsewhere it is the plain ArithmeticError that `:erlang.error(:badarith)`
//! raises, which rescue, catch and a crashed process report the same way.

use super::case::value_text;
use super::{Representation, actor_frames, located_error, sourced_error};
use crate::analysis::{ArithmeticBlame, ArithmeticFailure, TypedExpr};

/// The runtime error the failed case at `expr` returns; `subjects` are its
/// operands, bound to `_case_subject0` and on.
pub(super) fn raise(
    expr: &TypedExpr,
    subjects: &[TypedExpr],
    failure: &ArithmeticFailure,
    representation: Representation<'_>,
) -> String {
    let site = actor_frames::site(expr);
    let origin = representation.actor_frames.get(&site).copied();
    let cause = match failure.blame {
        Some(blame) if representation.arithmetic_blame.contains(&site) => {
            blamed(blame, subjects, representation)
        }
        _ => "RuntimeError::Arithmetic".to_owned(),
    };
    match origin {
        Some(origin) if representation.actor_failures.is_none() => {
            located_error(cause, origin, &expr.span, representation)
        }
        origin => sourced_error(cause, origin, &expr.span, representation),
    }
}

fn blamed(
    blame: ArithmeticBlame,
    subjects: &[TypedExpr],
    representation: Representation<'_>,
) -> String {
    let operand = |index: usize| {
        value_text(
            &format!("_case_subject{index}"),
            subjects[index].ty,
            representation,
        )
    };
    let function = blame.function();
    let (bindings, expression, arguments) = match blame {
        ArithmeticBlame::Infix(operator) => (
            format!("let _left = {}; let _right = {}; ", operand(0), operand(1)),
            format!("{{_left}} {operator} {{_right}}"),
            "{_left}, {_right}",
        ),
        ArithmeticBlame::Call(name) => (
            format!("let _left = {}; let _right = {}; ", operand(0), operand(1)),
            format!("{name}({{_left}}, {{_right}})"),
            "{_left}, {_right}",
        ),
        ArithmeticBlame::Negate => (
            format!("let _value = {}; ", operand(0)),
            "-({_value})".to_owned(),
            "{_value}",
        ),
        ArithmeticBlame::Plus => (
            format!("let _value = {}; ", operand(0)),
            "{_value} + 0".to_owned(),
            "{_value}, 0",
        ),
    };
    format!(
        "{{ {bindings}RuntimeError::ArithmeticBlame(Box::new(ArithmeticBlameText {{ expression: format!({expression:?}), frame: format!({:?}) }})) }}",
        format!(":erlang.{function}({arguments})")
    )
}

/// The runtime's text for a program with blamed arithmetic: the error's
/// variant and payload, its frame in the backtrace's depth, its class, and
/// the report's first lines.
pub(super) const PAYLOAD: &str = "#[derive(Debug)]\nstruct ArithmeticBlameText {\n    expression: String,\n    frame: String,\n}\n";
pub(super) const VARIANT: &str = "ArithmeticBlame(Box<ArithmeticBlameText>),";
pub(super) const FRAME: &str = " || matches!(failure.cause, Self::ArithmeticBlame(..))";
pub(super) const PATTERN: &str = " | Self::ArithmeticBlame(..)";

pub(super) fn report(otherwise: &str) -> String {
    format!(
        r#"if include_source && let Self::ArithmeticBlame(text) = self.source_error() {{
            eprintln!("** (ArithmeticError) {{ARITHMETIC_ERROR_MESSAGE}}: {{}}", text.expression);
            eprintln!("    {{}}", text.frame);
        }} else {{
            {otherwise}
        }}"#
    )
}
