use super::{Representation, Type, builtin_function_clause, coerce, prepend_improper, references};
use crate::analysis::{FlatCodepointCall, ImproperCodepointCall};

pub(super) fn outcome(call: &FlatCodepointCall, result: Type, rep: Representation<'_>) -> String {
    let shapes = rep.shapes;
    let clause = builtin_function_clause(":unicode_util.cp/1");
    let nested_clause = builtin_function_clause(":unicode_util.cpl/2");
    let Some(binary) = &call.binary else {
        let valid = integer_valid("first", rep);
        return format!(
            "if let Some(first) = _input.first() && !({valid}) {{
                return Err(if _input.len() == 1 {{ {clause} }} else {{ {nested_clause} }});
            }} _input"
        );
    };
    let classifier = classifier(call.item, rep);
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
    let typed_point = typed_point(rep);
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
        "match flat_codepoint({input}, false, |_item| {classifier}) {{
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

pub(super) fn improper_outcome(
    call: &ImproperCodepointCall,
    result: Type,
    rep: Representation<'_>,
) -> String {
    let shapes = rep.shapes;
    let input = references::variants("&_input", call.value.ty, "_list", shapes, |value, ty| {
        prepend_improper(
            "Vec::new()",
            &format!("(*({value})).clone()"),
            ty,
            call.item,
            Type::Binary,
            shapes,
        )
    });
    let classifier = classifier(call.item, rep);
    let point = coerce(typed_point(rep), Type::Integer, call.item, shapes);
    let rest = coerce("rest", Type::Binary, call.item, shapes);
    let list = |heads| {
        let value = format!("crate::ExnShared::new(({heads}, _terminal))");
        coerce(&value, call.list, result, shapes)
    };
    let existing = list("list");
    let found = list(&format!("tail.prepend([{point}, {rest}].into_iter())"));
    let terminal_point = coerce(
        &format!(
            "crate::ExnShared::new((List::from_array([{point}]), _terminal.byte_slice(width, len - width)))"
        ),
        call.list,
        result,
        shapes,
    );
    let empty = coerce("List::from_array([])", call.empty, result, shapes);
    let binary_error = coerce(
        r#"crate::ExnShared::new(("error", _terminal))"#,
        call.binary_error,
        result,
        shapes,
    );
    let list_error = coerce(
        r#"crate::ExnShared::new(("error", crate::ExnShared::new((list, _terminal))))"#,
        call.list_error,
        result,
        shapes,
    );
    let bad_integer = builtin_function_clause(":unicode_util.cpl/2");
    format!(
        "let (heads, _terminal) = crate::ExnShared::unwrap_or_clone({input});
        match flat_codepoint(heads, true, |_item| {classifier}) {{
            FlatCodepoint::Empty => {{
                let len = _terminal.byte_length();
                match first_utf8_codepoint(_terminal.as_bytes()) {{
                    Some((point, width)) => {terminal_point},
                    None if len == 0 => {empty},
                    None => {binary_error},
                }}
            }},
            FlatCodepoint::Existing(list) => {existing},
            FlatCodepoint::Found {{ point, rest, tail }} => {found},
            FlatCodepoint::InvalidList(list) => {list_error},
            FlatCodepoint::InvalidInteger {{ .. }} => return Err({bad_integer}),
            FlatCodepoint::InvalidBinary(_) => unreachable!(\"a head with a binary tail stays a list\"),
        }}"
    )
}

fn classifier(item: Type, rep: Representation<'_>) -> String {
    references::variants("_item", item, "_value", rep.shapes, |value, ty| {
        if ty == Type::Binary {
            format!("FlatCodepointInput::Binary({value})")
        } else {
            format!(
                "FlatCodepointInput::Integer {{ valid: {} }}",
                integer_valid(value, rep)
            )
        }
    })
}

fn integer_valid(value: &str, rep: Representation<'_>) -> String {
    if rep.bigint {
        format!("matches!({value}, Integer::Small(0..=0x10ffff))")
    } else {
        format!("matches!(*{value}, 0..=0x10ffff)")
    }
}

fn typed_point(rep: Representation<'_>) -> &'static str {
    if rep.bigint {
        "Integer::Small(i64::from(point))"
    } else {
        "i64::from(point)"
    }
}
