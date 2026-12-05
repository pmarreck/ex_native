use super::{bad_argument_remainder, point_value, scalar_projections};
use crate::analysis::{DeepUnicodeLayout, GraphemeLengthCall, NestedGraphemeCall};
use crate::emit::{Representation, Type, builtin_function_clause, coerce, unicode_conversion};
use unicode_conversion::deep::project_tail;

pub(super) fn outcome(
    call: &NestedGraphemeCall,
    layout: &DeepUnicodeLayout,
    result: Type,
    rep: Representation<'_>,
) -> String {
    let shapes = rep.shapes;
    let input =
        unicode_conversion::deep::chardata_input("&_input", call.value.ty, layout.scalar, rep);
    let (classifier, decoder, binary) = scalar_projections(layout.scalar, rep);
    let packers = unicode_conversion::deep::packers(layout, rep);
    let point = point_value(rep);
    let integer = coerce(point, Type::Integer, layout.scalar, shapes);
    let empty = coerce("List::from_array([])", call.proper, result, shapes);
    let proper = coerce("rest", call.proper, result, shapes);
    let improper = coerce("rest", call.improper, result, shapes);
    let success = project_tail(
        "rest.prepend(std::iter::once(head))",
        layout,
        r#"unreachable!("the returned grapheme heads a list")"#,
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
        &error(call.improper_error.expect("improper grapheme error type")),
    );
    let single = builtin_function_clause(":unicode_util.cp/1");
    let multiple = builtin_function_clause(":unicode_util.cpl/2");
    format!(
        r#"{packers}
        let mut points = Vec::new();
        let point_item = |point: u32| RecursiveItem::Leaf(DeepUnicodeItem::Scalar({integer}));
        match improper_grapheme({input}, &|_item| {classifier}, &|_item| {decoder}, &|value| {binary},
            |point| points.push(point)) {{
            Ok(None) => {empty},
            Ok(Some(rest)) => {{
                let head = if points.len() == 1 {{ point_item(points[0]) }} else {{
                    RecursiveItem::Branch(List::from_values(points.into_iter().map(point_item)))
                }};
                {success}
            }},
            Err(ChardataFault::Encoding(remainder)) => {failure},
            Err(ChardataFault::Integer {{ continuation }}) =>
                return Err(if continuation {{ {multiple} }} else {{ {single} }}),
            Err(ChardataFault::BadArgument) => return Err(RuntimeError::BifArgument("")),
        }}"#
    )
}

pub(super) fn length(
    call: &GraphemeLengthCall,
    layout: &DeepUnicodeLayout,
    rep: Representation<'_>,
) -> String {
    let input =
        unicode_conversion::deep::chardata_input("&_input", call.value.ty, layout.scalar, rep);
    let (classifier, decoder, binary) = scalar_projections(layout.scalar, rep);
    let packers = unicode_conversion::deep::packers(layout, rep);
    let improper = layout
        .levels
        .last()
        .expect("deep grapheme remainder")
        .improper
        .expect("deep grapheme tail")
        .0;
    let failure = project_tail(
        "remainder",
        layout,
        &bad_argument_remainder(call, Type::Binary, rep),
        &bad_argument_remainder(call, call.proper, rep),
        &bad_argument_remainder(call, improper, rep),
    );
    let length = if rep.bigint {
        "Integer::Small(length as i64)"
    } else {
        "length as i64"
    };
    let single = builtin_function_clause(":unicode_util.cp/1");
    let multiple = builtin_function_clause(":unicode_util.cpl/2");
    format!(
        r#"{packers}
        match count_improper_graphemes({input}, |_item| {classifier}, |_item| {decoder}, |value| {binary}) {{
            Ok(length) => {length},
            Err(ChardataFault::Encoding(remainder)) => {failure},
            Err(ChardataFault::Integer {{ continuation }}) =>
                return Err(if continuation {{ {multiple} }} else {{ {single} }}),
            Err(ChardataFault::BadArgument) => return Err(RuntimeError::BifArgument("")),
        }}"#
    )
}
