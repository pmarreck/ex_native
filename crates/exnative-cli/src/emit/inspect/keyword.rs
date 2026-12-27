use super::function;
use crate::analysis::Type;
use crate::shapes::{Repr, Shape, Shapes};
use std::fmt::Write as _;

pub(in crate::emit) fn keyword_item(ty: Type, shapes: &Shapes, render: bool) -> Option<String> {
    match shapes.get(ty) {
        Some(Shape::Tuple(fields)) if let [Type::Atom(_), value] = fields.as_slice() => {
            Some(if render {
                let nested = function(shapes.repr(*value));
                format!("out.keyword(item.0); {nested}(out, &item.1);")
            } else {
                "!item.0.starts_with(\"Elixir.\")".into()
            })
        }
        // A pair whose key may be an atom or another term, such as a
        // proplist, is a keyword item when its key is an atom.
        Some(Shape::Tuple(fields))
            if let [key, value] = fields.as_slice()
                && let Repr::Shape(id) = shapes.repr(*key)
                && let Some(Shape::Union(keys)) = shapes.get(*key)
                && let Some(index) = keys.iter().position(|&key| key.is_atom()) =>
        {
            Some(if render {
                let nested = function(shapes.repr(*value));
                format!(
                    "match &item.0 {{ Shape{id}::V{index}(key) => {{ out.keyword(key); {nested}(out, &item.1); }} _ => unreachable!(\"keyword item was checked\"), }}"
                )
            } else {
                format!(
                    "matches!(&item.0, Shape{id}::V{index}(key) if !key.starts_with(\"Elixir.\"))"
                )
            })
        }
        Some(Shape::Union(members)) => {
            let Repr::Shape(id) = shapes.repr(ty) else {
                unreachable!()
            };
            let mut arms = String::new();
            let mut covered = 0;
            for (index, &member) in members.iter().enumerate() {
                if let Some(body) = keyword_item(member, shapes, render) {
                    write!(arms, "Shape{id}::V{index}(item) => {{ {body} }}, ").unwrap();
                    covered += 1;
                }
            }
            if arms.is_empty() {
                return None;
            }
            let other = match render {
                _ if covered == members.len() => "",
                true => "_ => unreachable!(\"keyword item was checked\")",
                false => "_ => false",
            };
            Some(format!("match item {{ {arms} {other} }}"))
        }
        _ => None,
    }
}
