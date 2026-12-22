use super::{Shape, Type};
use crate::shapes::Repr;
use crate::shapes::Shapes;
use std::fmt::Write;

pub(super) const INVALID: &str =
    r#"return Err(RuntimeError::BifArgument("  * 1st argument: not a reference\n"))"#;

pub(super) fn variants(
    value: &str,
    ty: Type,
    binding: &str,
    shapes: &Shapes,
    mut branch: impl FnMut(&str, Type) -> String,
) -> String {
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(ty) {
        let mut code = format!("match {value} {{ ");
        for (index, &member) in members.iter().enumerate() {
            let action = branch(binding, member);
            write!(code, "Shape{id}::V{index}({binding}) => {action}, ").unwrap();
        }
        code.push('}');
        code
    } else {
        branch(value, ty)
    }
}

pub(super) fn equivalent(
    left: &str,
    left_type: Type,
    right: &str,
    right_type: Type,
    shapes: &Shapes,
) -> String {
    variants(
        left,
        left_type,
        "_message_ref",
        shapes,
        |left, left_type| {
            variants(
                right,
                right_type,
                "_target_ref",
                shapes,
                |right, right_type| {
                    if shapes.same_repr(left_type, right_type) && shapes.is_reference(left_type) {
                        format!("*({left}) == *({right})")
                    } else {
                        "false".into()
                    }
                },
            )
        },
    )
}
