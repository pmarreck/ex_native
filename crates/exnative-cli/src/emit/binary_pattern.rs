use super::{Representation, Shape, Type};
use crate::emit::owned;
use crate::shapes::Repr;
use std::fmt::Write as _;

pub(super) fn needles(value: &str, ty: Type, representation: Representation<'_>) -> String {
    if let (Repr::Shape(id), Some(Shape::Union(members))) = representation.shapes.layout(ty) {
        let mut result = format!("match {value} {{ ");
        for (index, &member) in members.iter().enumerate() {
            let branch = needles("_pattern_alternative", member, representation);
            write!(
                result,
                "Shape{id}::V{index}(_pattern_alternative) => {branch}, "
            )
            .unwrap();
        }
        result.push('}');
        return result;
    }

    if ty.is_binary() {
        return format!("List::from_array([{value}])");
    }
    if ty.is_binary_list() {
        return format!("List::from_values({value}.iter().cloned())");
    }

    match representation.shapes.list_element(ty) {
        Some(None) => "List::from_array([])".into(),
        Some(Some(Type::Binary)) => value.into(),
        Some(Some(element))
            if representation
                .shapes
                .alternatives(&element)
                .iter()
                .any(|ty| ty.is_binary()) =>
        {
            let item = representation.project_operand(
                &owned("*_needle", element, representation),
                element,
                Type::Binary,
            );
            format!(
                "{{ let mut _needles = Vec::with_capacity({value}.len());
                    for _needle in {value}.iter() {{
                        let Some(_needle) = {item} else {{ return Err(invalid_binary_pattern(1)); }};
                        _needles.push(_needle);
                    }}
                    List::from_values(_needles.into_iter())
                }}"
            )
        }
        _ => "{ return Err(invalid_binary_pattern(1)); }".into(),
    }
}

pub(super) fn split_needles(value: &str, ty: Type, representation: Representation<'_>) -> String {
    match representation.shapes.layout(ty) {
        (Repr::Shape(id), Some(Shape::Union(members))) => {
            let mut code = format!("match {value} {{ ");
            for (index, &member) in members.iter().enumerate() {
                let needles = split_needles("_member", member, representation);
                write!(code, "Shape{id}::V{index}(_member) => {needles}, ").unwrap();
            }
            code.push('}');
            code
        }
        (_, Some(Shape::Tuple(_))) => format!("{value}.1.needles({value}.0)?"),
        _ => needles(value, ty, representation),
    }
}
