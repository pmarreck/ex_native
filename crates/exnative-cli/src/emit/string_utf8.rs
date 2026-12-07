use super::{Representation, Type, binary_bytes_operand, builtin_function_clause, typed_operand};
use crate::analysis::{StringUtf8Operation, TypedExpr};

pub(super) fn result(
    operation: StringUtf8Operation,
    arguments: &[TypedExpr],
    representation: Representation<'_>,
) -> String {
    let text = arguments[0].ty;
    let option = arguments.get(1).map(|value| value.ty);
    let bytes = binary_bytes_operand("&_utf8_text", text, representation);
    match operation {
        StringUtf8Operation::Valid | StringUtf8Operation::ValidWithAlgorithm => {
            let error = builtin_function_clause("String.valid?/2");
            let validate_algorithm = option.map_or_else(String::new, |ty| {
                let algorithm = typed_operand("_utf8_option", ty, Type::ATOM, representation);
                format!(
                    "if !matches!({algorithm}, Some(\"default\" | \"fast_ascii\")) {{ return Err({error}); }} "
                )
            });
            format!(
                "{validate_algorithm} let _bytes = ({bytes}).ok_or_else(|| {error})?;
                    if std::str::from_utf8(_bytes).is_ok() {{ \"true\" }} else {{ \"false\" }}"
            )
        }
        StringUtf8Operation::ValidCharacter => format!(
            "let _valid = ({bytes}).and_then(|bytes| std::str::from_utf8(bytes).ok()).is_some_and(|text| {{
                let mut codepoints = text.chars();
                codepoints.next().is_some() && codepoints.next().is_none()
            }});
            if _valid {{ \"true\" }} else {{ \"false\" }}"
        ),
        StringUtf8Operation::ReplaceInvalid | StringUtf8Operation::ReplaceInvalidWith => {
            let error = builtin_function_clause("String.replace_invalid/2");
            let replacement = option.map_or_else(
                || r#"b"\xef\xbf\xbd".as_slice()"#.to_owned(),
                |ty| {
                    let replacement = binary_bytes_operand("&_utf8_option", ty, representation);
                    format!("({replacement}).ok_or_else(|| {error})?")
                },
            );
            let unchanged = if text == Type::Binary {
                "_utf8_text"
            } else {
                "Binary::from_buffer(_bytes.to_vec())"
            };
            format!(
                "let _bytes = ({bytes}).ok_or_else(|| {error})?;
                 match repair_invalid_utf8(_bytes, {replacement}) {{
                     Some(output) => Binary::from_buffer(output),
                     None => {unchanged},
                 }}"
            )
        }
        StringUtf8Operation::ByteSlice => {
            let error = builtin_function_clause("String.byte_slice/3");
            let text = typed_operand("_utf8_text", text, Type::Binary, representation);
            let start = typed_operand(
                "_utf8_option",
                arguments[1].ty,
                Type::Integer,
                representation,
            );
            let count = typed_operand("_utf8_count", arguments[2].ty, Type::Integer, representation);
            let offset = bounded_coordinate("_offset", representation.bigint);
            let length = bounded_coordinate("_length", representation.bigint);
            format!(
                "let _text = ({text}).ok_or_else(|| {error})?;
                 let _offset = ({start}).ok_or_else(|| {error})?;
                 let _length = ({count}).ok_or_else(|| {error})?;
                 let _offset = {offset};
                 let (_negative, _length) = {length};
                 if _negative {{ return Err({error}); }}
                 byte_slice_utf8(_text, _offset, _length)"
            )
        }
        StringUtf8Operation::Printable | StringUtf8Operation::PrintableWithLimit => {
            let error = builtin_function_clause("String.printable?/2");
            let limit = option.map_or_else(
                || "usize::MAX".to_owned(),
                |ty| {
                    let integer = typed_operand("&_utf8_option", ty, Type::Integer, representation);
                    let atom = typed_operand("_utf8_option.clone()", ty, Type::ATOM, representation);
                    let coordinate = bounded_coordinate("_number.clone()", representation.bigint);
                    format!(
                        "if let Some(_number) = {integer} {{
                             let (_negative, _limit) = {coordinate};
                             if _negative {{ return Err({error}); }}
                             _limit
                         }} else if matches!({atom}, Some(\"infinity\")) {{
                             usize::MAX
                         }} else {{ return Err({error}); }}"
                    )
                },
            );
            format!(
                "let _bytes = ({bytes}).ok_or_else(|| {error})?;
                 let _limit = {limit};
                 if printable_utf8(_bytes, _limit) {{ \"true\" }} else {{ \"false\" }}"
            )
        }
        StringUtf8Operation::Chunk => {
            let error = builtin_function_clause("String.chunk/2");
            let text = typed_operand("&_utf8_text", text, Type::Binary, representation);
            let mode = typed_operand("_utf8_option", arguments[1].ty, Type::ATOM, representation);
            format!(
                "let _text = ({text}).ok_or_else(|| {error})?;
                 let _chunks = if _text.byte_length() == 0 {{
                     Vec::new()
                 }} else {{
                     let _printable = match {mode} {{
                         Some(\"valid\") => false,
                         Some(\"printable\") => true,
                         _ => return Err({error}),
                     }};
                     chunk_utf8(_text, _printable)
                 }};
                 List::from_values(_chunks.into_iter())"
            )
        }
    }
}

fn bounded_coordinate(value: &str, bigint: bool) -> String {
    let small = "(number < 0, usize::try_from(number.unsigned_abs()).unwrap_or(usize::MAX))";
    if bigint {
        format!(
            "match {value} {{
                 Integer::Small(number) => {small},
                 Integer::Big(number) => (number.as_ref() < &IBig::from(0), usize::MAX),
             }}"
        )
    } else {
        format!("{{ let number = {value}; {small} }}")
    }
}
