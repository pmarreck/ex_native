use super::{Representation, Type, builtin_function_clause, coerce, references};
use crate::shapes::Shape;

pub(super) struct Layout {
    pub charlist: Type,
    pub pair: Type,
    pub list: Type,
    pub error: Type,
}

pub(super) fn charlist_result(
    input: Type,
    charlist: Type,
    item: Type,
    clustered: Type,
    result: Type,
    rep: Representation<'_>,
) -> String {
    let decode = if rep.bigint {
        "match value { Integer::Small(point @ 0..=0x10ffff) => Some(*point as u32), _ => None }"
    } else {
        "match *value { point @ 0..=0x10ffff => Some(point as u32), _ => None }"
    };
    let cluster = coerce("cluster", charlist, item, rep.shapes);
    let point = coerce("point.clone()", Type::Integer, item, rep.shapes);
    let empty = coerce("List::from_array([])", charlist, result, rep.shapes);
    let replaced = coerce(
        "List::from_values(result.into_iter())",
        clustered,
        result,
        rep.shapes,
    );
    let single = builtin_function_clause(":unicode_util.cp/1");
    let multiple = builtin_function_clause(":unicode_util.cpl/2");
    references::variants("&_text", input, "_chars", rep.shapes, |value, member| {
        if rep.shapes.list_element(member) == Some(None) {
            return empty.clone();
        }
        let unchanged = coerce(
            &format!("(*({value})).clone()"),
            charlist,
            result,
            rep.shapes,
        );
        format!(
            "match charlist_grapheme_width({value}, |value| {decode}) {{
            Ok(0 | 1) => {unchanged},
            Ok(width) => {{
                let mut points = ({value}).iter();
                let mut result = Vec::with_capacity(({value}).len() - width + 1);
                let cluster = points.by_ref().take(width).cloned().collect::<Vec<_>>();
                let cluster = List::from_values(cluster.into_iter());
                result.push({cluster});
                result.extend(points.map(|point| {point}));
                {replaced}
            }},
            Err(continuation) => return Err(if continuation {{ {multiple} }} else {{ {single} }}),
        }}"
        )
    })
}

pub(super) fn result(ty: Type, layout: Layout, rep: Representation<'_>) -> String {
    let shapes = rep.shapes;
    let Some(Shape::ImproperCons { head, .. }) = shapes.get(layout.pair) else {
        unreachable!("a binary grapheme has a cluster followed by a binary tail");
    };
    let Some(Some(item)) = shapes.list_element(layout.list) else {
        unreachable!("a proper grapheme result has typed items");
    };
    let point = if rep.bigint {
        "Integer::Small(i64::from(point))"
    } else {
        "i64::from(point)"
    };
    let tagged = |target| {
        let scalar = coerce("codepoint(first)", Type::Integer, target, shapes);
        let cluster = coerce("cluster()", layout.charlist, target, shapes);
        format!("if singleton {{ {scalar} }} else {{ {cluster} }}")
    };
    let cons_head = tagged(*head);
    let list_head = tagged(item);
    let list_tail = coerce("remainder()", Type::Binary, item, shapes);
    let pair = coerce(
        &format!("crate::ExnShared::new(({cons_head}, remainder()))"),
        layout.pair,
        ty,
        shapes,
    );
    let list = |contents: &str| coerce(contents, layout.list, ty, shapes);
    let empty = list("List::from_array([])");
    let only_cluster = list(&format!("List::from_array([{list_head}])"));
    let invalid_list = list(&format!("List::from_array([{list_head}, {list_tail}])"));
    let error = coerce(
        r#"crate::ExnShared::new(("error", _text))"#,
        layout.error,
        ty,
        shapes,
    );
    format!(
        r#"let bytes = _text.as_bytes(); match binary_grapheme(bytes) {{
            RawGrapheme::Empty => {empty},
            RawGrapheme::Invalid => {error},
            RawGrapheme::BadArgument => return Err(RuntimeError::BifArgument("")),
            RawGrapheme::Cluster {{ width, first, tail }} => {{
                let first_char = char::from_u32(first).expect("validated codepoint");
                let singleton = width == first_char.len_utf8();
                let codepoint = |point: u32| {point};
                let cluster = || List::reversed(std::str::from_utf8(&bytes[..width])
                    .expect("validated grapheme prefix").chars().rev().map(|c| codepoint(u32::from(c))));
                let remainder = || _text.byte_slice(width, bytes.len() - width);
                match tail {{
                    GraphemeTail::Binary => {pair},
                    GraphemeTail::EndOfList => {only_cluster},
                    GraphemeTail::InvalidInList => {invalid_list},
                }}
            }},
        }}"#
    )
}
