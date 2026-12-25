use super::{Representation, Shape, Type, recursive_list, references};
use crate::analysis::{UnicodeConversionCall, UnicodeEncoding};

pub(super) mod deep;

const INVALID_CHARDATA: &str = r#"return Err(RuntimeError::BifArgument("  * 1st argument: not valid character data (an iodata term)\n"))"#;

pub(super) fn conversion(
    call: &UnicodeConversionCall,
    result: Type,
    rep: Representation<'_>,
) -> String {
    let source = &call.input_encoding;
    let destination = &call.output_encoding;
    if source.dynamic().is_none() && destination.dynamic().is_none() {
        return convert(
            call,
            result,
            rep,
            matches!(source, UnicodeEncoding::Latin1),
            matches!(destination, UnicodeEncoding::Latin1),
        );
    }
    let modes = |encoding: &UnicodeEncoding| -> &[(bool, &str)] {
        match encoding {
            UnicodeEncoding::Utf8 => &[(false, "_")],
            UnicodeEncoding::Latin1 => &[(true, "_")],
            UnicodeEncoding::Dynamic(_) => &[(false, "false"), (true, "true")],
        }
    };
    let argument = |encoding: &UnicodeEncoding, variable: &'static str| match encoding {
        UnicodeEncoding::Utf8 => "\"utf8\"",
        UnicodeEncoding::Latin1 => "\"latin1\"",
        UnicodeEncoding::Dynamic(_) => variable,
    };
    let input = argument(source, "_unicode_source");
    let output = argument(destination, "_unicode_destination");
    let mut branches = String::new();
    use std::fmt::Write;
    for &(latin1_input, from_pattern) in modes(source) {
        for &(latin1_output, to_pattern) in modes(destination) {
            let body = convert(call, result, rep, latin1_input, latin1_output);
            write!(branches, "({from_pattern}, {to_pattern}) => {body}, ").unwrap();
        }
    }
    format!("match unicode_encodings({input}, {output})? {{ {branches} }}")
}

fn convert(
    call: &UnicodeConversionCall,
    result: Type,
    rep: Representation<'_>,
    latin1_input: bool,
    latin1_output: bool,
) -> String {
    let scalar = if rep.bigint {
        "|character| Integer::Small(character as i64)"
    } else {
        "|character| character as i64"
    };
    let success = |value: &str, ty| rep.shapes.convert(value, ty, result);
    let failure = |rest: &str, rest_type: Type| {
        let rest = rep.shapes.convert(rest, rest_type, call.remainder);
        let tuple = format!("crate::ExnShared::new((_kind, _converted, {rest}))");
        rep.shapes.convert(&tuple, call.error, result)
    };
    references::variants(
        "_unicode_input",
        call.value.ty,
        "_item",
        rep.shapes,
        |input, ty| {
            let ok = success("_converted", call.output);
            if ty.is_binary() {
                if latin1_input {
                    let converted = if !call.output.is_binary() {
                        format!("latin1_to_charlist({input}, {scalar})")
                    } else if latin1_output {
                        input.to_owned()
                    } else {
                        format!("latin1_to_utf8({input})")
                    };
                    return success(&converted, call.output);
                }
                let error = failure("_rest", Type::Binary);
                if !call.output.is_binary() {
                    return format!(
                        "{{ let (_converted, _failure) = unicode_binary_charlist({input}, {scalar});
                            match _failure {{
                                Some((_kind, _rest)) => {error},
                                None => {ok},
                            }}
                        }}"
                    );
                }
                if latin1_output {
                    let chunks = call
                        .latin1_chunk_remainder
                        .expect("Latin-1 chunk remainder list");
                    let chunk_error = failure("_rest", chunks);
                    return format!(
                        "{{ let (_converted, _failure) = utf8_to_latin1({input});
                            match _failure {{
                                Some((_kind, Latin1BinaryRemainder::Binary(_rest))) => {error},
                                Some((_kind, Latin1BinaryRemainder::Chunks(_rest))) => {chunk_error},
                                None => {ok},
                            }}
                        }}"
                    );
                }
                return format!(
                    "{{ let (_converted, _failure) = unicode_binary_prefix({input});
                match _failure {{
                    Some((_kind, _rest)) => {error},
                    None => {ok},
                }}
            }}"
                );
            }
            let latin1 = (latin1_input, latin1_output);
            if call.deep_remainder.is_some() && rep.shapes.is_elixir_list(ty) {
                return deep::conversion(call, (input, ty), scalar, rep, &ok, failure, latin1);
            }
            match rep.shapes.list_element(ty) {
                Some(None) => {
                    let empty = if call.output.is_binary() {
                        "Binary::Literal(&[])"
                    } else {
                        "List::from_array([])"
                    };
                    success(empty, call.output)
                }
                Some(Some(Type::Integer)) => {
                    let integer = if rep.bigint {
                        "|point| match point { Integer::Small(value) => u32::try_from(*value).ok(), Integer::Big(_) => None }"
                    } else {
                        "|point| u32::try_from(*point).ok()"
                    };
                    let max = if latin1_input || latin1_output {
                        0xff
                    } else {
                        0x10ffff
                    };
                    let converted = if call.output.is_binary() {
                        if latin1_output {
                            "Binary::from_buffer(_prefix.chars().map(|codepoint| codepoint as u8).collect())".to_owned()
                        } else {
                            "Binary::from_buffer(_prefix.into_bytes())".to_owned()
                        }
                    } else {
                        format!(
                            "List::from_values(_prefix.chars().map({scalar}).collect::<Vec<_>>().into_iter())"
                        )
                    };
                    let rest_type = if latin1_output {
                        call.integer_remainder
                    } else {
                        ty
                    };
                    let error = failure("_rest", rest_type);
                    let rest = if latin1_output {
                        latin1_integer_remainder(call, ty, rep)
                    } else {
                        String::new()
                    };
                    format!("{{ let (_prefix, _failure) = unicode_integer_prefix(&{input}, {max}, {integer});
                    let _converted = {converted};
                    match _failure {{
                        Some(_rest) => {{ let _kind = \"error\"; {rest} {error} }},
                        None => {ok},
                    }}
                }}")
                }
                Some(Some(_)) => {
                    nested_conversion(call, (input, ty), scalar, rep, &ok, failure, latin1)
                }
                None if matches!(rep.shapes.get(ty), Some(Shape::RecursiveList(_))) => {
                    nested_conversion(call, (input, ty), scalar, rep, &ok, failure, latin1)
                }
                None if matches!(
                    rep.shapes.get(ty),
                    Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. })
                ) =>
                {
                    if call.improper_remainder.is_some() {
                        nested_conversion(call, (input, ty), scalar, rep, &ok, failure, latin1)
                    } else {
                        INVALID_CHARDATA.into()
                    }
                }
                _ => INVALID_CHARDATA.into(),
            }
        },
    )
}

fn nested_conversion(
    call: &UnicodeConversionCall,
    source: (&str, Type),
    scalar: &str,
    rep: Representation<'_>,
    ok: &str,
    failure: impl Fn(&str, Type) -> String,
    latin1: (bool, bool),
) -> String {
    let (input, input_type) = source;
    let nested = call.nested_remainder.expect("nested Unicode result layout");
    let Some(Shape::RecursiveList(leaf)) = rep.shapes.get(nested) else {
        unreachable!("nested Unicode list shape")
    };
    let improper = matches!(
        rep.shapes.get(input_type),
        Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. })
    );
    let (list, tail) = if improper {
        let Some((list, tail)) = improper_input(input, input_type, rep, |value, ty| {
            recursive_list(value, ty, *leaf, true, rep.shapes)
        }) else {
            return INVALID_CHARDATA.into();
        };
        (
            list,
            format!("Some(({tail}).ok_or(INVALID_UNICODE_CHARDATA)?)"),
        )
    } else {
        (
            recursive_list(&format!("&{input}"), input_type, *leaf, false, rep.shapes),
            // Nested lists without improper tails end in binaries, if anywhere.
            "None::<&Binary>".into(),
        )
    };
    let fragment = references::variants("_part", *leaf, "_member", rep.shapes, |value, ty| {
        if ty.is_binary() {
            format!("UnicodeFragment::Binary({value})")
        } else if ty.is_integer() {
            integer_fragment(value, rep.bigint, latin1.1)
        } else {
            "UnicodeFragment::Invalid".to_owned()
        }
    });
    let binary = rep.shapes.convert("bytes", Type::Binary, *leaf);
    let (runtime, encodings, converted) =
        nested_runtime(latin1, call.check_nested_leaves, call.output, scalar);
    let binary_failure = failure("rest", Type::Binary);
    let list_failure = failure("rest", nested);
    let improper_failure = if improper {
        improper_failure(call, *leaf, nested, rep, failure)
    } else {
        "unreachable!(\"proper chardata cannot yield an improper remainder\")".into()
    };
    let improper = if improper_failure.starts_with("unreachable!") {
        ".."
    } else {
        "head, tail, pending"
    };
    format!(
        "{{ let _list = {list};
            let (_prefix, _failure) = {runtime}(&_list, {tail}, {encodings}, |_part| UnicodeInput::Fragment({fragment}), |bytes| {binary}, |_, _| unreachable!(\"the input has no nested improper lists\"))?;
            let _converted = {converted};
            match _failure {{
                Some((_kind, UnicodeRemainder::Binary(rest))) => {binary_failure},
                Some((_kind, UnicodeRemainder::List(rest))) => {list_failure},
                Some((_kind, UnicodeRemainder::Improper {{ {improper} }})) => {improper_failure},
                None => {ok},
            }}
        }}"
    )
}

fn integer_fragment(value: &str, bigint: bool, latin1_output: bool) -> String {
    let point = if bigint {
        format!(
            "match {value} {{ Integer::Small(value) => u32::try_from(*value).ok(), Integer::Big(_) => None }}"
        )
    } else {
        format!("u32::try_from(*{value}).ok()")
    };
    let negative = if !latin1_output {
        "false".to_owned()
    } else if bigint {
        format!(
            "match {value} {{ Integer::Small(value) => *value < 0, Integer::Big(value) => value.as_ref() < &IBig::from(0) }}"
        )
    } else {
        format!("*{value} < 0")
    };
    format!("UnicodeFragment::Integer {{ point: {point}, negative: {negative} }}")
}

fn nested_runtime(
    (latin1_input, latin1_output): (bool, bool),
    check: bool,
    output: Type,
    scalar: &str,
) -> (&'static str, String, String) {
    if latin1_output {
        return (
            "unicode_nested_to_latin1",
            latin1_input.to_string(),
            "_prefix".into(),
        );
    }
    let converted = if output.is_binary() {
        "Binary::from_buffer(_prefix.into_bytes())".to_owned()
    } else {
        format!("List::from_values(_prefix.chars().map({scalar}).collect::<Vec<_>>().into_iter())")
    };
    (
        "unicode_nested",
        format!("{latin1_input}, {check}"),
        converted,
    )
}

fn improper_input(
    input: &str,
    ty: Type,
    rep: Representation<'_>,
    item: impl Fn(&str, Type) -> String,
) -> Option<(String, String)> {
    let (list, part, ty) = improper_parts(input, ty, rep, item);
    rep.shapes
        .alternatives(&ty)
        .iter()
        .any(|ty| ty.is_binary())
        .then(|| {
            let tail = rep.project_operand(&format!("&({part})"), ty, Type::Binary);
            (list, tail)
        })
}

/// The converted items of an improper list, the expression of its terminal and
/// the terminal's type.
fn improper_parts(
    input: &str,
    ty: Type,
    rep: Representation<'_>,
    item: impl Fn(&str, Type) -> String,
) -> (String, String, Type) {
    let mut part = input.to_owned();
    let mut ty = ty;
    let mut prefix = Vec::new();
    while let Some(Shape::ImproperCons { head, tail }) = rep.shapes.get(ty) {
        prefix.push(item(&format!("&({part}).0"), *head));
        part = format!("({part}).1");
        ty = *tail;
    }
    let prefix = prefix.join(", ");
    let list = if let Some(Shape::ImproperList {
        item: element,
        terminal,
    }) = rep.shapes.get(ty)
    {
        let element = item("_element", *element);
        let list = format!(
            "List::from_values(({part}).0.iter().map(|_element| {element}).collect::<Vec<_>>().into_iter()).prepend([{prefix}].into_iter())"
        );
        part = format!("({part}).1");
        ty = *terminal;
        list
    } else {
        format!("List::from_array([{prefix}])")
    };
    (list, part, ty)
}

fn improper_failure(
    call: &UnicodeConversionCall,
    leaf: Type,
    nested: Type,
    rep: Representation<'_>,
    failure: impl Fn(&str, Type) -> String,
) -> String {
    let layout = call
        .improper_remainder
        .as_ref()
        .expect("improper Unicode result layout");
    let leaf = rep.shapes.convert("leaf.clone()", leaf, layout.item);
    let branch = rep.shapes.convert("branch.clone()", nested, layout.item);
    let pending_item = rep
        .shapes
        .list_element(layout.pending)
        .flatten()
        .expect("pending remainder item");
    let pending = rep.shapes.convert("pending", Type::Binary, pending_item);
    let rest = rep.shapes.convert("_rest", layout.list, pending_item);
    let with_pending = failure("rest", layout.pending);
    let without_pending = failure("_rest", layout.list);
    format!(
        "{{ let heads = head.iter().map(|item| match item {{
                RecursiveItem::Leaf(leaf) => {leaf},
                RecursiveItem::Branch(branch) => {branch},
            }}).collect::<Vec<_>>();
            let _rest = crate::ExnShared::new((List::from_values(heads.into_iter()), tail));
            if let Some(pending) = pending {{
                let rest = List::from_array([{pending}, {rest}]);
                {with_pending}
            }} else {{
                {without_pending}
            }}
        }}"
    )
}

fn latin1_integer_remainder(
    call: &UnicodeConversionCall,
    integers: Type,
    rep: Representation<'_>,
) -> String {
    let element = rep
        .shapes
        .list_element(call.integer_remainder)
        .flatten()
        .expect("Latin-1 remainder list");
    let negative = if rep.bigint {
        "match _bad_point { Integer::Small(value) => *value < 0, Integer::Big(value) => value.as_ref() < &IBig::from(0) }"
    } else {
        "*_bad_point < 0"
    };
    let first = rep
        .shapes
        .convert("List::from_array([_bad_point.clone()])", integers, element);
    let item = rep.shapes.convert("point.clone()", Type::Integer, element);
    format!(
        "let _bad_point = _rest.iter().next().expect(\"invalid codepoint remainder\");
         if {negative} {{
             return Err(RuntimeError::BifArgument(\"  * 1st argument: not valid character data (an iodata term)\\n\"));
         }}
         let mut _items = Vec::with_capacity(_rest.len());
         _items.push({first});
         _items.extend(_rest.iter().skip(1).map(|point| {item}));
         let _rest = List::from_values(_items.into_iter());"
    )
}
