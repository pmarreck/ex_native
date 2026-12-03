use super::{Representation, Type, coerce, references};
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
                if call.latin1 {
                    return success(&format!("latin1_to_utf8({input})"), call.output);
                }
                let converted = if call.output == Type::Binary {
                    "_prefix".into()
                } else {
                    format!("binary_to_charlist(_prefix, {scalar})?")
                };
                let error = failure("_rest", Type::Binary);
                return format!(
                    "{{ let (_prefix, _failure) = unicode_binary_prefix({input});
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
                let max = if call.latin1 { 0xff } else { 0x10ffff };
                let converted = if call.output == Type::Binary {
                    "Binary::from_buffer(_prefix.into_bytes())".to_owned()
                } else {
                    format!("List::from_values(_prefix.chars().map({scalar}).collect::<Vec<_>>().into_iter())")
                };
                let rest_type = integers_type(call, rep);
                let error = failure("_rest", rest_type);
                format!("{{ let (_prefix, _failure) = unicode_integer_prefix(&{input}, {max}, {integer});
                    let _converted = {converted};
                    match _failure {{
                        Some(_rest) => {{ let _kind = \"error\"; {error} }},
                        None => {ok},
                    }}
                }}")
            }
            _ => r#"return Err(RuntimeError::BifArgument("  * 1st argument: not valid character data (an iodata term)\n"))"#.into(),
        }
        },
    )
}

fn integers_type(call: &UnicodeConversionCall, rep: Representation<'_>) -> Type {
    rep.shapes
        .alternatives(&call.remainder)
        .iter()
        .copied()
        .find(|&member| rep.shapes.list_element(member) == Some(Some(Type::Integer)))
        .expect("integer-list remainder")
}
