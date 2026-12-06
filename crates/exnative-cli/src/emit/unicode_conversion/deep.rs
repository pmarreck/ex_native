use super::{INVALID_CHARDATA, improper_input, improper_parts, integer_fragment, nested_runtime};
use crate::analysis::{DeepUnicodeLayout, UnicodeConversionCall};
use crate::emit::{Representation, Shape, Type, coerce, references, type_name};
use std::fmt::Write;

const IMPROPER: &str = "unreachable!(\"improper chardata exceeds its compiled depth\")";
const INVALID: &str = "unreachable!(\"conversion validated the chardata structure\")";

pub(super) fn conversion(
    call: &UnicodeConversionCall,
    source: (&str, Type),
    scalar: &str,
    rep: Representation<'_>,
    ok: &str,
    failure: impl Fn(&str, Type) -> String,
    latin1: (bool, bool),
) -> String {
    let layout = call.deep_remainder.as_ref().expect("deep Unicode layout");
    let (input, input_type) = source;
    let input = format!("&({input})");
    let typed = layout.terminal != Type::Binary;
    let (head, tail, tail_setup) = if let Some(head) =
        source_proper(&input, input_type, layout, rep)
    {
        (head, "None".to_owned(), String::new())
    } else if typed && let Some((head, end)) = improper_source(&input, input_type, layout, rep) {
        // A typed terminal may be an invalid term, which raises badarg when
        // the walk reaches it and otherwise stays in an error remainder.
        (
            head,
            "_source_end.as_ref()".to_owned(),
            format!("let _source_end = Some(({end}).ok_or(INVALID_UNICODE_CHARDATA)?);"),
        )
    } else if let Some((head, tail)) = improper_input(&input, input_type, rep, |value, ty| {
        source_item(value, ty, layout, rep)
    }) {
        (
            head,
            format!("Some(({tail}).ok_or(INVALID_UNICODE_CHARDATA)?)"),
            String::new(),
        )
    } else {
        return INVALID_CHARDATA.into();
    };
    let fragment = references::variants("part", layout.scalar, "_leaf", rep.shapes, |value, ty| {
        if ty == Type::Binary {
            format!("UnicodeFragment::Binary({value})")
        } else if ty == Type::Integer {
            integer_fragment(value, rep.bigint, latin1.1)
        } else {
            // An invalid leaf term the layout carries: badarg when reached.
            "UnicodeFragment::Invalid".to_owned()
        }
    });
    let binary = coerce("bytes", Type::Binary, layout.scalar, rep.shapes);
    let leaf_type = type_name(layout.scalar, rep);
    let source_type = if typed {
        format!("List<RecursiveItem<DeepUnicodeItem<{leaf_type}, ChardataTerm<{leaf_type}>>>>")
    } else {
        format!("List<RecursiveItem<DeepUnicodeItem<{leaf_type}>>>")
    };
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
    let (runtime, encodings, converted) = nested_runtime(latin1, true, call.output, scalar);
    format!(
        "{{ {packers}
            let _source: {source_type} = {head};
            {tail_setup}
            let (_prefix, _failure) = {runtime}(
                &_source, {tail}, {encodings},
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

fn source_proper(
    value: &str,
    ty: Type,
    layout: &DeepUnicodeLayout,
    rep: Representation<'_>,
) -> Option<String> {
    if let Some(Shape::RecursiveList(leaf)) = rep.shapes.get(ty) {
        let element = source_leaf("_item", *leaf, layout, rep);
        return Some(format!("map_recursive_list({value}, &|_item| {element})"));
    }
    Some(match rep.shapes.list_element(ty)? {
        Some(element) => {
            let item = source_item("_item", element, layout, rep);
            format!(
                "List::from_values(({value}).iter().map(|_item| {item}).collect::<Vec<_>>().into_iter())"
            )
        }
        None => "List::from_array([])".into(),
    })
}

fn source_item(
    value: &str,
    ty: Type,
    layout: &DeepUnicodeLayout,
    rep: Representation<'_>,
) -> String {
    references::variants(value, ty, "_item", rep.shapes, |item, ty| {
        if let Some(list) = source_proper(item, ty, layout, rep) {
            format!("RecursiveItem::Branch({list})")
        } else {
            let leaf = source_leaf(item, ty, layout, rep);
            format!("RecursiveItem::Leaf({leaf})")
        }
    })
}

fn source_leaf(
    value: &str,
    ty: Type,
    layout: &DeepUnicodeLayout,
    rep: Representation<'_>,
) -> String {
    let scalar = layout.scalar;
    let scalars = rep.shapes.alternatives(&scalar);
    references::variants(value, ty, "_leaf", rep.shapes, |leaf, ty| {
        // Integers, binaries, and invalid leaf terms that the layout's scalar
        // carries keep their value; the walker classifies the latter as invalid.
        if matches!(ty, Type::Binary | Type::Integer) || scalars.contains(&ty) {
            let value = coerce(&format!("(*({leaf})).clone()"), ty, scalar, rep.shapes);
            return format!("DeepUnicodeItem::Scalar({value})");
        }
        if let Some((head, end)) = improper_source(leaf, ty, layout, rep) {
            return format!(
                "match {end} {{
                    Some(tail) => DeepUnicodeItem::Improper(crate::ExnShared::new(({head}, tail))),
                    None => DeepUnicodeItem::Invalid,
                }}"
            );
        }
        "DeepUnicodeItem::Invalid".into()
    })
}

/// The items and terminal of an improper list value for the walker. The
/// terminal is an `Option` of the layout's end type: the binary for an untyped
/// layout, or a `ChardataTerm` that also carries an invalid terminal term.
fn improper_source(
    value: &str,
    ty: Type,
    layout: &DeepUnicodeLayout,
    rep: Representation<'_>,
) -> Option<(String, String)> {
    if layout.terminal == Type::Binary {
        let (head, tail) = improper_input(value, ty, rep, |value, ty| {
            source_item(value, ty, layout, rep)
        })?;
        return Some((head, format!("({tail}).cloned()")));
    }
    if !matches!(
        rep.shapes.get(ty),
        Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. })
    ) {
        return None;
    }
    let (head, part, terminal) = improper_parts(value, ty, rep, |value, ty| {
        source_item(value, ty, layout, rep)
    });
    let scalar = layout.scalar;
    let scalars = rep.shapes.alternatives(&scalar);
    let end = type_name(scalar, rep);
    let tail = references::variants(
        &format!("&({part})"),
        terminal,
        "_end",
        rep.shapes,
        |end_value, end_type| {
            if end_type == Type::Binary {
                format!("Some(ChardataTerm::Binary((*({end_value})).clone()))")
            } else if scalars.contains(&end_type) {
                let term = coerce(
                    &format!("(*({end_value})).clone()"),
                    end_type,
                    scalar,
                    rep.shapes,
                );
                format!("Some(ChardataTerm::Invalid({term}))")
            } else {
                format!("None::<ChardataTerm<{end}>>")
            }
        },
    );
    Some((head, tail))
}

pub(in crate::emit) fn chardata_input(
    value: &str,
    input: Type,
    layout: &DeepUnicodeLayout,
    rep: Representation<'_>,
) -> String {
    let typed = layout.terminal != Type::Binary;
    let terminals = rep.shapes.alternatives(&layout.terminal);
    references::variants(value, input, "_source", rep.shapes, |value, ty| {
        if typed && ty != Type::Binary && terminals.contains(&ty) {
            // The input is itself an invalid term, such as the tail of an
            // improper remainder; the walker raises function_clause for it.
            let term = coerce(
                &format!("(*({value})).clone()"),
                ty,
                layout.scalar,
                rep.shapes,
            );
            format!("ChardataTail::End(ChardataTerm::Invalid({term}))")
        } else if ty == Type::Binary {
            let bytes = format!("(*({value})).clone()");
            if typed {
                format!("ChardataTail::End(ChardataTerm::Binary({bytes}))")
            } else {
                format!("ChardataTail::End({bytes})")
            }
        } else if let Some(head) = source_proper(value, ty, layout, rep) {
            format!("ChardataTail::List({head}, None)")
        } else {
            let (head, end) =
                improper_source(value, ty, layout, rep).expect("validated improper grapheme input");
            format!(
                "ChardataTail::list({head}, Some(({end}).expect(\"validated chardata terminal\")))"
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
    // A remainder is a list or starts with a binary: success prepends the
    // grapheme, and an encoding fault starts at its malformed binary. So only
    // an improper list, never the bare remainder, ends in an invalid term.
    let binary_end = if layout.terminal == Type::Binary {
        format!("ChardataTail::End(rest) => {{ {binary} }},")
    } else {
        format!(
            "ChardataTail::End(ChardataTerm::Binary(rest)) => {{ {binary} }},
            ChardataTail::End(ChardataTerm::Invalid(_)) =>
                unreachable!(\"a chardata remainder ending in an invalid term is a list\"),"
        )
    };
    format!(
        "match {value} {{
            {binary_end}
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
    let typed = layout.terminal != Type::Binary;
    let (input, end) = if typed {
        (
            format!("List<RecursiveItem<DeepUnicodeItem<{scalar}, ChardataTerm<{scalar}>>>>"),
            format!("ChardataTerm<{scalar}>"),
        )
    } else {
        (
            format!("List<RecursiveItem<DeepUnicodeItem<{scalar}>>>"),
            "Binary".to_owned(),
        )
    };
    let terminal = terminal_projection(layout, rep);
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
                "fn pack_improper_{depth}(list: &{input}, tail: {end}) -> {output} {{
                    let head = list.iter().map(|item| match item {{
                        RecursiveItem::Branch(list) => {branch},
                        RecursiveItem::Leaf(DeepUnicodeItem::Scalar(value)) => {scalar},
                        RecursiveItem::Leaf(DeepUnicodeItem::Improper(list)) => {nested},
                        RecursiveItem::Leaf(DeepUnicodeItem::Invalid) => {INVALID},
                    }}).collect::<Vec<_>>();
                    crate::ExnShared::new((List::from_values(head.into_iter()), {terminal}))
                }}"
            )
            .unwrap();
        }
    }
    functions
}

/// Converts `tail`, the walker's end value, to the layout's terminal type: the
/// binary itself when untyped, otherwise the binary or invalid term it holds.
fn terminal_projection(layout: &DeepUnicodeLayout, rep: Representation<'_>) -> String {
    let terminal = layout.terminal;
    if terminal == Type::Binary {
        return "tail".into();
    }
    let ends = rep.shapes.alternatives(&terminal);
    let binary = coerce("value", Type::Binary, terminal, rep.shapes);
    let term = references::variants("&value", layout.scalar, "_term", rep.shapes, |value, ty| {
        if ty != Type::Binary && ends.contains(&ty) {
            coerce(&format!("(*({value})).clone()"), ty, terminal, rep.shapes)
        } else {
            "unreachable!(\"a chardata terminal term comes from an invalid input terminal\")".into()
        }
    });
    format!(
        "match tail {{ ChardataTerm::Binary(value) => {binary}, ChardataTerm::Invalid(value) => {term} }}"
    )
}
