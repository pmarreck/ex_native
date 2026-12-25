use super::{INVALID_CHARDATA, improper_input, improper_parts, integer_fragment, nested_runtime};
use crate::analysis::{DeepUnicodeLayout, UnicodeConversionCall};
use crate::emit::owned;
use crate::emit::{Representation, Shape, Type, references};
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
    let typed = !layout.terminal.is_binary();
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
        if ty.is_binary() {
            format!("UnicodeFragment::Binary({value})")
        } else if ty.is_integer() {
            integer_fragment(value, rep.bigint, latin1.1)
        } else {
            // An invalid leaf term the layout carries: badarg when reached.
            "UnicodeFragment::Invalid".to_owned()
        }
    });
    let binary = rep.shapes.convert("bytes", Type::Binary, layout.scalar);
    let leaf_type = rep.rust_type(layout.scalar);
    let source_type = if typed {
        format!("List<RecursiveItem<DeepUnicodeItem<{leaf_type}, ChardataTerm<{leaf_type}>>>>")
    } else {
        format!("List<RecursiveItem<DeepUnicodeItem<{leaf_type}>>>")
    };
    let packers = packers(layout, rep);
    let depth = layout.levels.len() - 1;
    let top = &layout.levels[depth];
    let improper = top.improper.expect("deep Unicode improper remainder").0;
    let pending = rep.shapes.convert("pending", Type::Binary, top.proper_item);
    let rest_item = rep.shapes.convert("_rest", improper, top.proper_item);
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
        if matches!(ty, Type::Binary | Type::Integer) || rep.shapes.contains_repr(scalars, ty) {
            let value = rep
                .shapes
                .convert(&owned(&format!("*({leaf})"), ty, rep), ty, scalar);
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
    if layout.terminal.is_binary() {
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
    let end = rep.rust_type(scalar);
    let tail = references::variants(
        &format!("&({part})"),
        terminal,
        "_end",
        rep.shapes,
        |end_value, end_type| {
            if end_type.is_binary() {
                format!(
                    "Some(ChardataTerm::Binary({}))",
                    owned(&format!("*({end_value})"), end_type, rep)
                )
            } else if rep.shapes.contains_repr(scalars, end_type) {
                let term = rep.shapes.convert(
                    &owned(&format!("*({end_value})"), end_type, rep),
                    end_type,
                    scalar,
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
    let typed = !layout.terminal.is_binary();
    let terminals = rep.shapes.alternatives(&layout.terminal);
    references::variants(value, input, "_source", rep.shapes, |value, ty| {
        if typed && !ty.is_binary() && rep.shapes.contains_repr(terminals, ty) {
            // The input is itself an invalid term, such as the tail of an
            // improper remainder; the walker raises function_clause for it.
            let term =
                rep.shapes
                    .convert(&owned(&format!("*({value})"), ty, rep), ty, layout.scalar);
            format!("ChardataTail::End(ChardataTerm::Invalid({term}))")
        } else if ty.is_binary() {
            let bytes = owned(&format!("*({value})"), ty, rep);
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
    let binary_end = if layout.terminal.is_binary() {
        // The caller may only state that this end cannot occur.
        let rest = if binary.contains("rest") { "rest" } else { "_" };
        format!("ChardataTail::End({rest}) => {{ {binary} }},")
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
    let scalar = rep.rust_type(layout.scalar);
    let typed = !layout.terminal.is_binary();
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
        let output = rep.rust_type(level.proper);
        let scalar = rep
            .shapes
            .convert("value.clone()", layout.scalar, level.proper_item);
        let nested = match level.improper {
            Some((improper, _)) => rep.shapes.convert(
                &format!("pack_improper_{depth}(&list.0, list.1.clone())"),
                improper,
                level.proper_item,
            ),
            None => IMPROPER.into(),
        };
        let list = level.improper.map_or("_", |_| "list");
        write!(
            functions,
            "fn pack_proper_{depth}(list: &{input}) -> {output} {{
                map_recursive_list(list, &|item| match item {{
                    DeepUnicodeItem::Scalar(value) => {scalar},
                    DeepUnicodeItem::Improper({list}) => {nested},
                    DeepUnicodeItem::Invalid => {INVALID},
                }})
            }}"
        )
        .unwrap();
        if let Some((output, item)) = level.improper {
            let previous_depth = depth - 1;
            let previous = &layout.levels[previous_depth];
            let scalar = rep.shapes.convert("value.clone()", layout.scalar, item);
            let branch = rep.shapes.convert(
                &format!("pack_proper_{previous_depth}(list)"),
                previous.proper,
                item,
            );
            let nested = match previous.improper {
                Some((improper, _)) => rep.shapes.convert(
                    &format!("pack_improper_{previous_depth}(&list.0, list.1.clone())"),
                    improper,
                    item,
                ),
                None => IMPROPER.into(),
            };
            let list = previous.improper.map_or("_", |_| "list");
            let output = rep.rust_type(output);
            write!(
                functions,
                "fn pack_improper_{depth}(list: &{input}, tail: {end}) -> {output} {{
                    let head = list.iter().map(|item| match item {{
                        RecursiveItem::Branch(list) => {branch},
                        RecursiveItem::Leaf(DeepUnicodeItem::Scalar(value)) => {scalar},
                        RecursiveItem::Leaf(DeepUnicodeItem::Improper({list})) => {nested},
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
    if terminal.is_binary() {
        return "tail".into();
    }
    let ends = rep.shapes.alternatives(&terminal);
    let binary = rep.shapes.convert("value", Type::Binary, terminal);
    let term = references::variants("&value", layout.scalar, "_term", rep.shapes, |value, ty| {
        if !ty.is_binary() && rep.shapes.contains_repr(ends, ty) {
            rep.shapes
                .convert(&owned(&format!("*({value})"), ty, rep), ty, terminal)
        } else {
            "unreachable!(\"a chardata terminal term comes from an invalid input terminal\")".into()
        }
    });
    format!(
        "match tail {{ ChardataTerm::Binary(value) => {binary}, ChardataTerm::Invalid(value) => {term} }}"
    )
}
