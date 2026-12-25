use super::{Representation, Shape, Type};
use crate::emit::actor_delay;
use crate::emit::owned;
use crate::shapes::Repr;

pub(super) fn next(
    value: &str,
    layout: Type,
    continuation: Option<Type>,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    match shapes.layout(layout) {
        (Repr::Integer, _) => {
            let timeout = actor_delay(value, layout, representation);
            format!("({timeout}).ok().map(gen_server::Next::Receive)")
        }
        (Repr::Atom, _) => format!(
            "matches!({value}, \"hibernate\" | \"infinity\").then_some(gen_server::Next::Receive(None))"
        ),
        (_, Some(Shape::Tuple(fields))) if matches!(fields.as_slice(), [Type::Atom(_), _]) => {
            let Some(continuation) = continuation else {
                return "None".into();
            };
            if !shapes.may_have_tuple_tag(layout, layout, "continue") {
                return "None".into();
            }
            let payload = shapes.convert(
                &owned(&format!("({value}).1"), fields[1], representation),
                fields[1],
                continuation,
            );
            format!(
                "if ({value}).0 == \"continue\" {{ Some(gen_server::Next::Continue({payload})) }} else {{ None }}"
            )
        }
        (Repr::Shape(id), Some(Shape::Union(members))) => {
            let mut arms = format!("match {value} {{ ");
            for (index, &member) in members.iter().enumerate() {
                let branch = next("member", member, continuation, representation);
                arms.push_str(&crate::emit::layout::variant_arm(id, index, &branch));
            }
            arms.push('}');
            arms
        }
        _ => "None".into(),
    }
}
