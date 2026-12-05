use super::{Representation, Shape, Type, coerce, recursive_list, references, typed_operand};
use crate::analysis::UnicodeConversionCall;

pub(super) mod deep;

const INVALID_CHARDATA: &str = r#"return Err(RuntimeError::BifArgument("  * 1st argument: not valid character data (an iodata term)\n"))"#;

pub(super) fn conversion(
    call: &UnicodeConversionCall,
    result: Type,
    rep: Representation<'_>,
) -> String {
    let scalar = if rep.bigint {
        "|character| Integer::Small(character as i64)"
    } else {
        "|character| character as i64"
    };
    let success = |value: &str, ty| coerce(value, ty, result, rep.shapes);
    let failure = |rest: &str, rest_type: Type| {
        let rest = coerce(rest, rest_type, call.remainder, rep.shapes);
        let tuple = format!("crate::ExnShared::new((_kind, _converted, {rest}))");
        coerce(&tuple, call.error, result, rep.shapes)
    };
    references::variants(
        "_unicode_input",
        call.value.ty,
        "_item",
        rep.shapes,
        |input, ty| {
            let ok = success("_converted", call.output);
            if ty == Type::Binary {
                if call.latin1_input {
                    let converted = if call.latin1_output {
                        input.to_owned()
                    } else {
                        format!("latin1_to_utf8({input})")
                    };
                    return success(&converted, call.output);
                }
                let error = failure("_rest", Type::Binary);
                if call.output != Type::Binary {
                    return format!(
                        "{{ let (_converted, _failure) = unicode_binary_charlist({input}, {scalar});
                            match _failure {{
                                Some((_kind, _rest)) => {error},
                                None => {ok},
                            }}
                        }}"
                    );
                }
                let convert = if call.latin1_output {
                    "utf8_to_latin1"
                } else {
                    "unicode_binary_prefix"
                };
                return format!(
                    "{{ let (_converted, _failure) = {convert}({input});
                match _failure {{
                    Some((_kind, _rest)) => {error},
                    None => {ok},
                }}
            }}"
                );
            }
            if let Some(layout) = &call.deep_remainder
                && rep.shapes.is_elixir_list(ty)
            {
                return deep::conversion(call, layout, (input, ty), scalar, rep, &ok, failure);
            }
            match rep.shapes.list_element(ty) {
                Some(None) => {
                    let empty = if call.output == Type::Binary {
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
                    let max = if call.latin1_input || call.latin1_output {
                        0xff
                    } else {
                        0x10ffff
                    };
                    let converted = if call.output == Type::Binary {
                        if call.latin1_output {
                            "Binary::from_buffer(_prefix.chars().map(|codepoint| codepoint as u8).collect())".to_owned()
                        } else {
                            "Binary::from_buffer(_prefix.into_bytes())".to_owned()
                        }
                    } else {
                        format!(
                            "List::from_values(_prefix.chars().map({scalar}).collect::<Vec<_>>().into_iter())"
                        )
                    };
                    let error = failure("_rest", call.integer_remainder);
                    let rest = if call.latin1_output {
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
                Some(Some(_)) => nested_conversion(call, input, ty, scalar, rep, &ok, failure),
                None if matches!(rep.shapes.get(ty), Some(Shape::RecursiveList(_))) => {
                    nested_conversion(call, input, ty, scalar, rep, &ok, failure)
                }
                None if matches!(
                    rep.shapes.get(ty),
                    Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. })
                ) =>
                {
                    if call.improper_remainder.is_some() {
                        nested_conversion(call, input, ty, scalar, rep, &ok, failure)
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
    input: &str,
    input_type: Type,
    scalar: &str,
    rep: Representation<'_>,
    ok: &str,
    failure: impl Fn(&str, Type) -> String,
) -> String {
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
            "None".into(),
        )
    };
    let fragment = references::variants("_part", *leaf, "_member", rep.shapes, |value, ty| {
        if ty == Type::Binary {
            format!("UnicodeFragment::Binary({value})")
        } else if ty == Type::Integer {
            let integer = if rep.bigint {
                format!(
                    "match {value} {{ Integer::Small(value) => u32::try_from(*value).ok(), Integer::Big(_) => None }}"
                )
            } else {
                format!("u32::try_from(*{value}).ok()")
            };
            format!("UnicodeFragment::Integer({integer})")
        } else {
            "UnicodeFragment::Invalid".to_owned()
        }
    });
    let binary = coerce("bytes", Type::Binary, *leaf, rep.shapes);
    let converted = if call.output == Type::Binary {
        "Binary::from_buffer(_prefix.into_bytes())".to_owned()
    } else {
        format!("List::from_values(_prefix.chars().map({scalar}).collect::<Vec<_>>().into_iter())")
    };
    let binary_failure = failure("rest", Type::Binary);
    let list_failure = failure("rest", nested);
    let improper_failure = if improper {
        improper_failure(call, *leaf, nested, rep, failure)
    } else {
        "unreachable!(\"proper chardata cannot yield an improper remainder\")".into()
    };
    let latin1 = call.latin1_input;
    let check = call.check_nested_leaves;
    format!(
        "{{ let _list = {list};
            let (_prefix, _failure) = unicode_nested(&_list, {tail}, {latin1}, {check}, |_part| UnicodeInput::Fragment({fragment}), |bytes| {binary}, |_, _| unreachable!(\"the input has no nested improper lists\"))?;
            let _converted = {converted};
            match _failure {{
                Some((_kind, UnicodeRemainder::Binary(rest))) => {binary_failure},
                Some((_kind, UnicodeRemainder::List(rest))) => {list_failure},
                Some((_kind, UnicodeRemainder::Improper {{ head, tail, pending }})) => {improper_failure},
                None => {ok},
            }}
        }}"
    )
}

fn improper_input(
    input: &str,
    ty: Type,
    rep: Representation<'_>,
    item: impl Fn(&str, Type) -> String,
) -> Option<(String, String)> {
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
    rep.shapes
        .alternatives(&ty)
        .contains(&Type::Binary)
        .then(|| {
            let tail = typed_operand(&format!("&({part})"), ty, Type::Binary, rep);
            (list, tail)
        })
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
    let leaf = coerce("leaf.clone()", leaf, layout.item, rep.shapes);
    let branch = coerce("branch.clone()", nested, layout.item, rep.shapes);
    let pending_item = rep
        .shapes
        .list_element(layout.pending)
        .flatten()
        .expect("pending remainder item");
    let pending = coerce("pending", Type::Binary, pending_item, rep.shapes);
    let rest = coerce("_rest", layout.list, pending_item, rep.shapes);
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
    let first = coerce(
        "List::from_array([_bad_point.clone()])",
        integers,
        element,
        rep.shapes,
    );
    let item = coerce("point.clone()", Type::Integer, element, rep.shapes);
    format!(
        "let _bad_point = _rest.first().expect(\"invalid codepoint remainder\");
         if {negative} {{
             return Err(RuntimeError::BifArgument(\"  * 1st argument: not valid character data (an iodata term)\\n\"));
         }}
         let mut _items = Vec::with_capacity(_rest.len());
         _items.push({first});
         _items.extend(_rest.iter().skip(1).map(|point| {item}));
         let _rest = List::from_values(_items.into_iter());"
    )
}
