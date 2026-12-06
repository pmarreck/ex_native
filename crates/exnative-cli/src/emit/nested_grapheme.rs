use super::{
    Representation, Type, builtin_function_clause, case, coerce, recursive_list, references,
};
use crate::analysis::{GraphemeLengthCall, NestedGraphemeCall};

mod deep;

pub(super) fn scalar_projections(leaf: Type, rep: Representation<'_>) -> (String, String, String) {
    let shapes = rep.shapes;
    let decode = |value: &str| {
        if rep.bigint {
            format!(
                "match {value} {{ Integer::Small(point @ 0..=0x10ffff) => Some(*point as u32), _ => None }}"
            )
        } else {
            format!("match *{value} {{ point @ 0..=0x10ffff => Some(point as u32), _ => None }}")
        }
    };
    let classifier = references::variants("_item", leaf, "_value", shapes, |value, ty| match ty {
        Type::Integer => format!(
            "NestedPointInput::Integer {{ valid: ({}).is_some() }}",
            decode(value)
        ),
        Type::Binary => format!("NestedPointInput::Binary({value})"),
        _ => "NestedPointInput::Invalid".into(),
    });
    let decoder = references::variants("_item", leaf, "_value", shapes, |value, ty| {
        if ty == Type::Integer {
            decode(value)
        } else {
            "None".into()
        }
    });
    (
        classifier,
        decoder,
        coerce("value", Type::Binary, leaf, shapes),
    )
}

pub(super) fn point_value(rep: Representation<'_>) -> &'static str {
    if rep.bigint {
        "Integer::Small(i64::from(point))"
    } else {
        "i64::from(point)"
    }
}

fn invocation(
    function: &str,
    input: &str,
    leaf: Type,
    rep: Representation<'_>,
) -> (String, String) {
    let (classifier, decoder, binary) = scalar_projections(leaf, rep);
    let point = point_value(rep);
    let integer = coerce("point_value(point)", Type::Integer, leaf, rep.shapes);
    (
        format!("let point_value = |point: u32| {point}; let integer = |point: u32| {integer};"),
        format!(
            "{function}({input}, |_item| {classifier}, |_item| {decoder}, integer, |value| {binary})"
        ),
    )
}

pub(super) fn outcome(call: &NestedGraphemeCall, result: Type, rep: Representation<'_>) -> String {
    if let Some(layout) = &call.deep {
        return deep::outcome(call, layout, result, rep);
    }
    let shapes = rep.shapes;
    let input = recursive_list("&_input", call.value.ty, call.leaf, false, shapes);
    let (setup, scan) = invocation("nested_grapheme", &input, call.leaf, rep);
    let empty = coerce("List::from_array([])", call.proper, result, shapes);
    let proper = coerce(
        "rest.prepend(std::iter::once(head))",
        call.proper,
        result,
        shapes,
    );
    let improper = coerce(
        "crate::ExnShared::new((heads.prepend(std::iter::once(cluster())), tail))",
        call.improper,
        result,
        shapes,
    );
    let scalar = coerce(
        "point_value(points[0])",
        Type::Integer,
        call.cluster,
        shapes,
    );
    let charlist = coerce(
        "List::from_values(points.iter().copied().map(point_value))",
        call.charlist,
        call.cluster,
        shapes,
    );
    let dotted_point = coerce("point.clone()", Type::Integer, call.cluster, shapes);
    let dotted_head = references::variants("leaf", call.leaf, "_value", shapes, |value, ty| {
        if ty == Type::Integer {
            format!("{{ let point = {value}; {dotted_point} }}")
        } else {
            // The codepoint walker only constructs an improper prefix from integers.
            "unreachable!(\"dotted chardata prefix contains only decoded integers\")".into()
        }
    });
    let invalid_binary = coerce(
        r#"crate::ExnShared::new(("error", rest))"#,
        call.binary_error,
        result,
        shapes,
    );
    let invalid_list = coerce(
        r#"crate::ExnShared::new(("error", rest))"#,
        call.list_error,
        result,
        shapes,
    );
    let single = builtin_function_clause(":unicode_util.cp/1");
    let multiple = builtin_function_clause(":unicode_util.cpl/2");
    format!(
        r#"{setup}
        match {scan} {{
            Ok(None) => {empty},
            Ok(Some(NestedGraphemeCluster {{ points, rest }})) => {{
                let cluster = || if points.len() == 1 {{ {scalar} }} else {{ {charlist} }};
                match rest {{
                    NestedGraphemeTail::Proper(rest) => {{
                        let head = if points.len() == 1 {{
                            RecursiveItem::Leaf(integer(points[0]))
                        }} else {{
                            RecursiveItem::Branch(List::from_values(
                                points.iter().copied().map(|point| RecursiveItem::Leaf(integer(point)))
                            ))
                        }};
                        {proper}
                    }}
                    NestedGraphemeTail::Binary(tail) => {{
                        let heads = List::from_array([]);
                        {improper}
                    }}
                    NestedGraphemeTail::Dotted(prefix, tail) => {{
                        let converted: Vec<_> = prefix.iter().map(|leaf| {dotted_head}).collect();
                        let heads = List::from_values(converted.into_iter());
                        {improper}
                    }}
                }}
            }}
            Err(NestedGraphemeFault::Encoding(NestedGraphemeTail::Proper(rest))) => {invalid_list},
            Err(NestedGraphemeFault::Encoding(NestedGraphemeTail::Binary(rest))) => {invalid_binary},
            Err(NestedGraphemeFault::Encoding(NestedGraphemeTail::Dotted(..))) =>
                unreachable!("encoding faults contain a binary or a proper list"),
            Err(NestedGraphemeFault::Integer {{ continuation }}) =>
                return Err(if continuation {{ {multiple} }} else {{ {single} }}),
            Err(NestedGraphemeFault::BadArgument) => return Err(RuntimeError::BifArgument("")),
        }}"#
    )
}

pub(super) fn length(call: &GraphemeLengthCall, rep: Representation<'_>) -> String {
    if let Some(layout) = &call.deep {
        return deep::length(call, layout, rep);
    }
    let shapes = rep.shapes;
    let input = references::variants("&_input", call.value.ty, "_member", shapes, |value, ty| {
        if ty == Type::Binary {
            format!("NestedGraphemeTail::Binary((*({value})).clone())")
        } else {
            let list = recursive_list(value, ty, call.leaf, false, shapes);
            format!("NestedGraphemeTail::Proper({list})")
        }
    });
    let (setup, count) = invocation("count_nested_graphemes", &input, call.leaf, rep);
    let length = if rep.bigint {
        "Integer::Small(length as i64)"
    } else {
        "length as i64"
    };
    let invalid_list = bad_argument_remainder(call, call.proper, rep);
    let invalid_binary = bad_argument_remainder(call, Type::Binary, rep);
    let single = builtin_function_clause(":unicode_util.cp/1");
    let multiple = builtin_function_clause(":unicode_util.cpl/2");
    format!(
        r#"{setup}
        match {count} {{
            Ok(length) => {length},
            Err(NestedGraphemeFault::Encoding(NestedGraphemeTail::Proper(rest))) => {invalid_list},
            Err(NestedGraphemeFault::Encoding(NestedGraphemeTail::Binary(rest))) => {invalid_binary},
            Err(NestedGraphemeFault::Encoding(NestedGraphemeTail::Dotted(..))) =>
                unreachable!("encoding faults contain a binary or a proper list"),
            Err(NestedGraphemeFault::Integer {{ continuation }}) =>
                return Err(if continuation {{ {multiple} }} else {{ {single} }}),
            Err(NestedGraphemeFault::BadArgument) => return Err(RuntimeError::BifArgument("")),
        }}"#
    )
}

fn bad_argument_remainder(
    call: &GraphemeLengthCall,
    source: Type,
    rep: Representation<'_>,
) -> String {
    let inspected = case::value_text("&rest", source, rep);
    let reason = match rep.match_exception_terms.binary_search(&call.error) {
        Ok(member) => {
            let remainder = coerce("rest", source, call.remainder, rep.shapes);
            format!(
                r#"Some(Box::new(MatchExceptionTerm::V{member}(crate::ExnShared::new(("badarg", {remainder})))))"#
            )
        }
        Err(_) => "None".to_owned(),
    };
    format!("return Err(RuntimeError::BadArgumentValue({inspected}, {reason}))")
}
