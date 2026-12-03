use super::{Representation, Shape, Type, references};

pub(super) fn options(ty: Type, rep: Representation<'_>) -> String {
    references::variants("_modifiers", ty, "_list", rep.shapes, |value, ty| match rep
        .shapes
        .list_element(ty)
    {
        Some(None) => "(false, false)".into(),
        Some(Some(element)) => {
            let modifier =
                references::variants("_modifier", element, "_variant", rep.shapes, |value, ty| {
                    let invalid = error("invalid modifier");
                    if ty == Type::Atom {
                        format!(
                            "match *{value} {{
                                \"positive\" => positive = true,
                                \"monotonic\" => monotonic = true,
                                _ => {invalid},
                            }}"
                        )
                    } else {
                        invalid
                    }
                });
            format!(
                "{{ let mut positive = false; let mut monotonic = false;
                    for _modifier in {value}.iter() {{ {modifier}; }}
                    (positive, monotonic) }}"
            )
        }
        None => {
            let reason = if matches!(
                rep.shapes.get(ty),
                Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. })
            ) {
                "not a proper list"
            } else {
                "not a list"
            };
            error(reason)
        }
    })
}

fn error(reason: &str) -> String {
    let argument = format!("  * 1st argument: {reason}\n");
    format!("return Err(RuntimeError::BifArgument({argument:?}))")
}
