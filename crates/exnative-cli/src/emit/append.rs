//! `left ++ right` with nothing on the right. As in Erlang, that is the same list and
//! not a copy, so a loop that adds nothing does not take work for the whole list.
use super::{Repr, Shape, Shapes, Type};
use std::fmt::Write as _;

/// The start of an expression that is `_left` if the list `_right` is empty. The code
/// that makes a new list has to follow it. Empty if that never applies, or if the
/// result has another layout than `_left`.
pub(super) fn unless_nothing(left: Type, right: Type, result: Type, shapes: &Shapes) -> String {
    match is_empty("_right", right, shapes) {
        Some(empty) if shapes.same_repr(left, result) => format!("if {empty} {{ _left }} else "),
        _ => String::new(),
    }
}

/// A test for the empty list, unless no value of the type is one.
fn is_empty(value: &str, ty: Type, shapes: &Shapes) -> Option<String> {
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(ty) {
        let tests: Vec<_> = members
            .iter()
            .map(|&member| is_empty("_member", member, shapes))
            .collect();
        if tests.iter().all(Option::is_none) {
            return None;
        }
        let mut test = format!("(match &{value} {{ ");
        for (index, member) in tests.iter().enumerate() {
            let member = member.as_deref().unwrap_or("false");
            write!(test, "Shape{id}::V{index}(_member) => {member}, ").unwrap();
        }
        test.push_str("})");
        return Some(test);
    }
    shapes
        .list_element(ty)
        .map(|_| format!("{value}.len() == 0"))
}
