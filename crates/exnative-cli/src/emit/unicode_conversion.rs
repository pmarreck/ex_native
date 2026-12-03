use super::{Representation, Shape, Type, coerce, recursive_list, references};
use crate::analysis::UnicodeConversionCall;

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
                let convert = if call.latin1_output {
                    "utf8_to_latin1"
                } else {
                    "unicode_binary_prefix"
                };
                let converted = if call.output == Type::Binary {
                    "_prefix".into()
                } else {
                    format!("binary_to_charlist(_prefix, {scalar})?")
                };
                let error = failure("_rest", Type::Binary);
                return format!(
                    "{{ let (_prefix, _failure) = {convert}({input});
                let _converted = {converted};
                match _failure {{
                    Some((_kind, _rest)) => {error},
                    None => {ok},
                }}
            }}"
                );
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
                    format!("List::from_values(_prefix.chars().map({scalar}).collect::<Vec<_>>().into_iter())")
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
            _ => r#"return Err(RuntimeError::BifArgument("  * 1st argument: not valid character data (an iodata term)\n"))"#.into(),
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
    let list = recursive_list(&format!("&{input}"), input_type, *leaf, false, rep.shapes);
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
    let latin1 = call.latin1_input;
    let check = call.check_nested_leaves;
    format!(
        "{{ let _list = {list};
            let (_prefix, _failure) = unicode_nested(&_list, {latin1}, {check}, |_part| {fragment}, |bytes| {binary})?;
            let _converted = {converted};
            match _failure {{
                Some((_kind, UnicodeRemainder::Binary(rest))) => {binary_failure},
                Some((_kind, UnicodeRemainder::List(rest))) => {list_failure},
                None => {ok},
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
