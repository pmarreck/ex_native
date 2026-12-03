use super::{Representation, Type, builtin_function_clause, coerce, references};
use crate::analysis::FlatCodepointCall;

pub(super) fn outcome(call: &FlatCodepointCall, result: Type, rep: Representation<'_>) -> String {
    let shapes = rep.shapes;
    let clause = builtin_function_clause(":unicode_util.cp/1");
    let nested_clause = builtin_function_clause(":unicode_util.cpl/2");
    let integer_valid = |value: &str| {
        if rep.bigint {
            format!("matches!({value}, Integer::Small(0..=0x10ffff))")
        } else {
            format!("matches!(*{value}, 0..=0x10ffff)")
        }
    };
    let Some(binary) = &call.binary else {
        let valid = integer_valid("first");
        return format!(
            "if let Some(first) = _input.first() && !({valid}) {{
                return Err(if _input.len() == 1 {{ {clause} }} else {{ {nested_clause} }});
            }} _input"
        );
    };
    let classifier = references::variants("_item", call.item, "_value", shapes, |value, ty| {
        if ty == Type::Binary {
            format!("FlatCodepointInput::Binary({value})")
        } else {
            format!(
                "FlatCodepointInput::Integer {{ valid: {} }}",
                integer_valid(value)
            )
        }
    });
    let into_proper = |value: &str| {
        if call.item == binary.element {
            value.to_owned()
        } else {
            let item = coerce("item.clone()", call.item, binary.element, shapes);
            format!(
                "List::from_values({value}.iter().map(|item| {item}).collect::<Vec<_>>().into_iter())"
            )
        }
    };
    let typed_point = if rep.bigint {
        "Integer::Small(i64::from(point))"
    } else {
        "i64::from(point)"
    };
    let proper = |value: &str| coerce(value, binary.proper, result, shapes);
    let empty = proper("List::from_array([])");
    let existing = proper(&into_proper("list"));
    let found = coerce(
        &format!("crate::ExnShared::new(({typed_point}, rest))"),
        binary.found,
        result,
        shapes,
    );
    let first = coerce(typed_point, Type::Integer, binary.element, shapes);
    let remainder = coerce("rest", Type::Binary, binary.element, shapes);
    let proper_found = proper(&format!(
        "({}).prepend([{first}, {remainder}].into_iter())",
        into_proper("tail")
    ));
    let error = |value, ty| {
        coerce(
            &format!(r#"crate::ExnShared::new(("error", {value}))"#),
            ty,
            result,
            shapes,
        )
    };
    let binary_error = error("rest", binary.binary_error);
    let list_error = error("list", binary.list_error);
    let input = if call.value.ty == Type::BinaryList {
        "List::from_values(_input.iter().cloned())"
    } else {
        "_input"
    };
    format!(
        "match flat_codepoint({input}, |_item| {classifier}) {{
            FlatCodepoint::Empty => {empty},
            FlatCodepoint::Existing(list) => {existing},
            FlatCodepoint::Found {{ point, rest, tail }} => {{
                if tail.len() == 0 {{ {found} }} else {{ {proper_found} }}
            }},
            FlatCodepoint::InvalidBinary(rest) => {binary_error},
            FlatCodepoint::InvalidList(list) => {list_error},
            FlatCodepoint::InvalidInteger {{ has_tail }} => {{
                return Err(if has_tail {{ {nested_clause} }} else {{ {clause} }});
            }},
        }}"
    )
}
