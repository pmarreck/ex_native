use super::{Representation, Type, builtin_function_clause, coerce, recursive_list, references};
use crate::analysis::{DeepUnicodeLayout, NestedCodepointCall};

pub(super) fn outcome(call: &NestedCodepointCall, result: Type, rep: Representation<'_>) -> String {
    if let Some(layout) = &call.deep {
        return improper_outcome(call, layout, result, rep);
    }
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

fn improper_outcome(
    call: &NestedCodepointCall,
    layout: &DeepUnicodeLayout,
    result: Type,
    rep: Representation<'_>,
) -> String {
    use super::nested_grapheme::{point_value, scalar_projections};
    use super::unicode_conversion::deep::{chardata_input, packers, project_tail};

    let shapes = rep.shapes;
    let input = chardata_input("&_input", call.value.ty, layout.scalar, rep);
    let (classifier, decoder, binary) = scalar_projections(layout.scalar, rep);
    let integer = coerce(point_value(rep), Type::Integer, layout.scalar, shapes);
    let packers = packers(layout, rep);
    let empty = coerce("List::from_array([])", call.proper, result, shapes);
    let proper = coerce("rest", call.proper, result, shapes);
    let improper = coerce("rest", call.improper, result, shapes);
    let success = project_tail(
        "rest.prepend(std::iter::once(head))",
        layout,
        r#"unreachable!("the returned codepoint heads a list")"#,
        &proper,
        &improper,
    );
    let error = |source| {
        coerce(
            r#"crate::ExnShared::new(("error", rest))"#,
            source,
            result,
            shapes,
        )
    };
    let failure = project_tail(
        "remainder",
        layout,
        &error(call.binary_error),
        &error(call.list_error),
        &error(call.improper_error.expect("improper codepoint error type")),
    );
    let single = builtin_function_clause(":unicode_util.cp/1");
    let multiple = builtin_function_clause(":unicode_util.cpl/2");
    format!(
        r#"{packers}
        match ({input}).read(&|_item| {classifier}, &|_item| {decoder}, &|value| {binary}) {{
            Ok(None) => {empty},
            Ok(Some((point, rest))) => {{
                let head = RecursiveItem::Leaf(DeepUnicodeItem::Scalar({integer}));
                {success}
            }},
            Err(ChardataFault::Encoding(remainder)) => {failure},
            Err(ChardataFault::Integer {{ continuation }}) =>
                return Err(if continuation {{ {multiple} }} else {{ {single} }}),
            Err(ChardataFault::BadArgument) => return Err(RuntimeError::BifArgument("")),
        }}"#
    )
}
