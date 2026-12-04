use super::{Representation, Type, builtin_function_clause, coerce, recursive_list, references};
use crate::analysis::NestedCodepointCall;

pub(super) fn outcome(call: &NestedCodepointCall, result: Type, rep: Representation<'_>) -> String {
    let shapes = rep.shapes;
    let input = recursive_list("&_input", call.value.ty, call.item, false, shapes);
    let classifier = references::variants("_item", call.item, "_value", shapes, |value, ty| {
        if ty == Type::Binary {
            format!("NestedPointInput::Binary({value})")
        } else {
            let valid = if rep.bigint {
                format!("matches!({value}, Integer::Small(0..=0x10ffff))")
            } else {
                format!("matches!(*{value}, 0..=0x10ffff)")
            };
            format!("NestedPointInput::Integer {{ valid: {valid} }}")
        }
    });
    let point = if rep.bigint {
        "Integer::Small(i64::from(point))"
    } else {
        "i64::from(point)"
    };
    let integer = coerce(point, Type::Integer, call.item, shapes);
    let binary = coerce("value", Type::Binary, call.item, shapes);
    let proper = coerce("rest", call.proper, result, shapes);
    let improper = coerce(
        "crate::ExnShared::new((heads, rest))",
        call.improper,
        result,
        shapes,
    );
    let invalid_list = coerce(
        r#"crate::ExnShared::new(("error", rest))"#,
        call.list_error,
        result,
        shapes,
    );
    let invalid_binary = coerce(
        r#"crate::ExnShared::new(("error", rest))"#,
        call.binary_error,
        result,
        shapes,
    );
    let clause = builtin_function_clause(":unicode_util.cp/1");
    let continuation_clause = builtin_function_clause(":unicode_util.cpl/2");
    format!(
        "match nested_codepoint({input}, |_item| {classifier}, |point| {integer}, |value| {binary}) {{
            NestedPoint::Proper(rest) => {proper},
            NestedPoint::Improper(heads, rest) => {improper},
            NestedPoint::InvalidList(rest) => {invalid_list},
            NestedPoint::InvalidBinary(rest) => {invalid_binary},
            NestedPoint::InvalidInteger {{ continuation }} => {{
                return Err(if continuation {{ {continuation_clause} }} else {{ {clause} }});
            }},
        }}"
    )
}
