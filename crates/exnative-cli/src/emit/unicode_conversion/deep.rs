use super::{INVALID_CHARDATA, improper_input};
use crate::analysis::{DeepUnicodeLayout, UnicodeConversionCall};
use crate::emit::{Representation, Shape, Type, coerce, references, type_name};
use std::fmt::Write;

const IMPROPER: &str = "unreachable!(\"improper chardata exceeds its compiled depth\")";
const INVALID: &str = "unreachable!(\"conversion validated the chardata structure\")";

pub(super) fn conversion(
    call: &UnicodeConversionCall,
    layout: &DeepUnicodeLayout,
    source: (&str, Type),
    scalar: &str,
    rep: Representation<'_>,
    ok: &str,
    failure: impl Fn(&str, Type) -> String,
) -> String {
    let (input, input_type) = source;
    let input = format!("&({input})");
    let (head, tail) = if let Some(head) = source_proper(&input, input_type, layout.scalar, rep) {
        (head, "None".to_owned())
    } else if let Some((head, tail)) = improper_input(&input, input_type, rep, |value, ty| {
        source_item(value, ty, layout.scalar, rep)
    }) {
        (
            head,
            format!("Some(({tail}).ok_or(INVALID_UNICODE_CHARDATA)?)"),
        )
    } else {
        return INVALID_CHARDATA.into();
    };
    let fragment = references::variants("part", layout.scalar, "_leaf", rep.shapes, |value, ty| {
        if ty == Type::Binary {
            format!("UnicodeFragment::Binary({value})")
        } else {
            let point = if rep.bigint {
                format!(
                    "match {value} {{ Integer::Small(number) => u32::try_from(*number).ok(), Integer::Big(_) => None }}"
                )
            } else {
                format!("u32::try_from(*{value}).ok()")
            };
            format!("UnicodeFragment::Integer({point})")
        }
    });
    let binary = coerce("bytes", Type::Binary, layout.scalar, rep.shapes);
    let packers = packers(layout, rep);
    let depth = layout.levels.len() - 1;
    let top = &layout.levels[depth];
    let improper = top.improper.expect("deep Unicode improper remainder").0;
    let pending = coerce("pending", Type::Binary, top.proper_item, rep.shapes);
    let rest_item = coerce("_rest", improper, top.proper_item, rep.shapes);
    let with_pending = failure("rest", top.proper);
    let without_pending = failure("_rest", improper);
    let binary_failure = failure("rest", Type::Binary);
    let proper_failure = failure("rest", top.proper);
    let converted = if call.output == Type::Binary {
        "Binary::from_buffer(_prefix.into_bytes())".to_owned()
    } else {
        format!("List::from_values(_prefix.chars().map({scalar}).collect::<Vec<_>>().into_iter())")
    };
    let latin1 = call.latin1_input;
    format!(
        "{{ {packers}
            let _source = {head};
            let (_prefix, _failure) = unicode_nested(
                &_source, {tail}, {latin1}, true,
                |item| match item {{
                    DeepUnicodeItem::Scalar(part) => UnicodeInput::Fragment({fragment}),
                    DeepUnicodeItem::Improper(list) => UnicodeInput::Improper(&list.0, &list.1),
                    DeepUnicodeItem::Invalid => UnicodeInput::Fragment(UnicodeFragment::Invalid),
                }},
                |bytes| DeepUnicodeItem::Scalar({binary}),
                |head, tail| DeepUnicodeItem::Improper(crate::ExnShared::new((head, tail))),
            )?;
            let _converted = {converted};
            match _failure {{
                Some((_kind, UnicodeRemainder::Binary(rest))) => {binary_failure},
                Some((_kind, UnicodeRemainder::List(rest))) => {{
                    let rest = pack_proper_{depth}(&rest);
                    {proper_failure}
                }},
                Some((_kind, UnicodeRemainder::Improper {{ head, tail, pending }})) => {{
                    let _rest = pack_improper_{depth}(&head, tail);
                    if let Some(pending) = pending {{
                        let rest = List::from_array([
                            RecursiveItem::Leaf({pending}), RecursiveItem::Leaf({rest_item}),
                        ]);
                        {with_pending}
                    }} else {{
                        {without_pending}
                    }}
                }},
                None => {ok},
            }}
        }}"
    )
}

fn source_proper(value: &str, ty: Type, scalar: Type, rep: Representation<'_>) -> Option<String> {
    if let Some(Shape::RecursiveList(leaf)) = rep.shapes.get(ty) {
        let element = source_leaf("_item", *leaf, scalar, rep);
        return Some(format!("map_recursive_list({value}, &|_item| {element})"));
    }
    Some(match rep.shapes.list_element(ty)? {
        Some(element) => {
            let item = source_item("_item", element, scalar, rep);
            format!(
                "List::from_values(({value}).iter().map(|_item| {item}).collect::<Vec<_>>().into_iter())"
            )
        }
        None => "List::from_array([])".into(),
    })
}

fn source_item(value: &str, ty: Type, scalar: Type, rep: Representation<'_>) -> String {
    references::variants(value, ty, "_item", rep.shapes, |item, ty| {
        if let Some(list) = source_proper(item, ty, scalar, rep) {
            format!("RecursiveItem::Branch({list})")
        } else {
            let leaf = source_leaf(item, ty, scalar, rep);
            format!("RecursiveItem::Leaf({leaf})")
        }
    })
}

fn source_leaf(value: &str, ty: Type, scalar: Type, rep: Representation<'_>) -> String {
    references::variants(value, ty, "_leaf", rep.shapes, |leaf, ty| {
        if matches!(ty, Type::Binary | Type::Integer) {
            let value = coerce(&format!("(*({leaf})).clone()"), ty, scalar, rep.shapes);
            return format!("DeepUnicodeItem::Scalar({value})");
        }
        if let Some((head, tail)) = improper_input(leaf, ty, rep, |value, ty| {
            source_item(value, ty, scalar, rep)
        }) {
            return format!(
                "match {tail} {{
                    Some(tail) => DeepUnicodeItem::Improper(crate::ExnShared::new(({head}, tail.clone()))),
                    None => DeepUnicodeItem::Invalid,
                }}"
            );
        }
        "DeepUnicodeItem::Invalid".into()
    })
}

pub(in crate::emit) fn chardata_input(
    value: &str,
    input: Type,
    scalar: Type,
    rep: Representation<'_>,
) -> String {
    references::variants(value, input, "_source", rep.shapes, |value, ty| {
        if ty == Type::Binary {
            format!("ChardataTail::Binary((*({value})).clone())")
        } else if let Some(head) = source_proper(value, ty, scalar, rep) {
            format!("ChardataTail::List({head}, None)")
        } else {
            let (head, tail) = improper_input(value, ty, rep, |value, ty| {
                source_item(value, ty, scalar, rep)
            })
            .expect("validated improper grapheme input");
            format!(
                "ChardataTail::list({head}, Some(({tail}).expect(\"binary chardata tail\").clone()))"
            )
        }
    })
}

pub(in crate::emit) fn project_tail(
    value: &str,
    layout: &DeepUnicodeLayout,
    binary: &str,
    proper: &str,
    improper: &str,
) -> String {
    let depth = layout.levels.len() - 1;
    format!(
        "match {value} {{
            ChardataTail::Binary(rest) => {{ {binary} }},
            ChardataTail::List(items, None) => {{
                let rest = pack_proper_{depth}(&items);
                {proper}
            }},
            ChardataTail::List(items, Some(tail)) => {{
                let rest = pack_improper_{depth}(&items, tail);
                {improper}
            }},
        }}"
    )
}

pub(in crate::emit) fn packers(layout: &DeepUnicodeLayout, rep: Representation<'_>) -> String {
    let scalar = type_name(layout.scalar, rep);
    let input = format!("List<RecursiveItem<DeepUnicodeItem<{scalar}>>>");
    let mut functions = String::new();
    for (depth, level) in layout.levels.iter().enumerate() {
        let output = type_name(level.proper, rep);
        let scalar = coerce(
            "value.clone()",
            layout.scalar,
            level.proper_item,
            rep.shapes,
        );
        let nested = match level.improper {
            Some((improper, _)) => coerce(
                &format!("pack_improper_{depth}(&list.0, list.1.clone())"),
                improper,
                level.proper_item,
                rep.shapes,
            ),
            None => IMPROPER.into(),
        };
        write!(
            functions,
            "fn pack_proper_{depth}(list: &{input}) -> {output} {{
                map_recursive_list(list, &|item| match item {{
                    DeepUnicodeItem::Scalar(value) => {scalar},
                    DeepUnicodeItem::Improper(list) => {nested},
                    DeepUnicodeItem::Invalid => {INVALID},
                }})
            }}"
        )
        .unwrap();
        if let Some((output, item)) = level.improper {
            let previous_depth = depth - 1;
            let previous = &layout.levels[previous_depth];
            let scalar = coerce("value.clone()", layout.scalar, item, rep.shapes);
            let branch = coerce(
                &format!("pack_proper_{previous_depth}(list)"),
                previous.proper,
                item,
                rep.shapes,
            );
            let nested = match previous.improper {
                Some((improper, _)) => coerce(
                    &format!("pack_improper_{previous_depth}(&list.0, list.1.clone())"),
                    improper,
                    item,
                    rep.shapes,
                ),
                None => IMPROPER.into(),
            };
            let output = type_name(output, rep);
            write!(
                functions,
                "fn pack_improper_{depth}(list: &{input}, tail: Binary) -> {output} {{
                    let head = list.iter().map(|item| match item {{
                        RecursiveItem::Branch(list) => {branch},
                        RecursiveItem::Leaf(DeepUnicodeItem::Scalar(value)) => {scalar},
                        RecursiveItem::Leaf(DeepUnicodeItem::Improper(list)) => {nested},
                        RecursiveItem::Leaf(DeepUnicodeItem::Invalid) => {INVALID},
                    }}).collect::<Vec<_>>();
                    crate::ExnShared::new((List::from_values(head.into_iter()), tail))
                }}"
            )
            .unwrap();
        }
    }
    functions
}
