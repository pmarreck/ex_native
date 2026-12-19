//! Top OTP frame for runtime failures. File names and line numbers are
//! checked against the pinned OTP source by the actor comparisons.
use super::{Representation, Type};

pub(super) fn failure(
    error: &str,
    (module, function, arity, line): (&str, &str, usize, usize),
    (file, location): (Type, Type),
    repr: Representation<'_>,
) -> String {
    let integer = |value: &str| {
        if repr.bigint {
            format!("Integer::Small({value})")
        } else {
            value.to_owned()
        }
    };
    let point = integer("i64::from(point)");
    let file = repr.shapes.convert(
        &format!("List::from_values(\"{module}.erl\".bytes().map(|point| {point}))"),
        file,
        location,
    );
    let line = repr
        .shapes
        .convert(&integer(&line.to_string()), Type::Integer, location);
    let arity = integer(&arity.to_string());
    format!(
        r#"{{
        let location = List::from_array([crate::ExnShared::new(("file", {file})), crate::ExnShared::new(("line", {line}))]);
        let stack = List::from_array([crate::ExnShared::new(("{module}", "{function}", {arity}, location))]);
        crate::ExnShared::new(("{error}", stack))
    }}"#
    )
}
