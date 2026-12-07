use super::{Representation, Shape, Type, coerce};
use crate::emit::actor_delay;
use std::fmt::Write;

pub(super) fn next(
    value: &str,
    layout: Type,
    continuation: Option<Type>,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    match (layout, shapes.get(layout)) {
        (Type::Integer, _) => {
            let timeout = actor_delay(value, layout, representation);
            format!("({timeout}).ok().map(gen_server::Next::Receive)")
        }
        (Type::Atom(_), _) => format!(
            "matches!({value}, \"hibernate\" | \"infinity\").then_some(gen_server::Next::Receive(None))"
        ),
        (_, Some(Shape::Tuple(fields))) if matches!(fields.as_slice(), [Type::Atom(_), _]) => {
            let Some(continuation) = continuation else {
                return "None".into();
            };
            if !shapes.may_have_tuple_tag(layout, layout, "continue") {
                return "None".into();
            }
            let payload = coerce(
                &format!("({value}).1.clone()"),
                fields[1],
                continuation,
                shapes,
            );
            format!(
                "if ({value}).0 == \"continue\" {{ Some(gen_server::Next::Continue({payload})) }} else {{ None }}"
            )
        }
        (Type::Shape(id), Some(Shape::Union(members))) => {
            let mut arms = format!("match {value} {{ ");
            for (index, &member) in members.iter().enumerate() {
                let branch = next("member", member, continuation, representation);
                write!(arms, "Shape{id}::V{index}(member) => {branch}, ").unwrap();
            }
            arms.push('}');
            arms
        }
        _ => "None".into(),
    }
}
