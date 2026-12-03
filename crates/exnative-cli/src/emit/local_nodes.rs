use super::{Representation, Shape, Type, references};
use crate::analysis::TypedExpr;

pub(super) fn list(selector: &TypedExpr, rep: Representation<'_>) -> String {
    let not_atom = r#"RuntimeError::BifArgument("  * 1st argument: not a valid node type\n")"#;
    let not_all_atoms =
        r#"RuntimeError::BifArgument("  * 1st argument: not a list of valid node types\n")"#;
    let invalid_input = r#"RuntimeError::BifArgument(
        "  * 1st argument: not a valid node type or list of valid node types\n"
    )"#;
    let classify_element = |name, element| {
        references::variants(name, element, "_atom", rep.shapes, |value, ty| {
            if ty == Type::Atom {
                format!("local_node_selector({value})")
            } else {
                "None".into()
            }
        })
    };
    let scan = |value: &str, item: String| {
        format!(
            "{{ let mut selected = false;
                for _kind in {value}.iter() {{ selected |= ({item}).ok_or({not_all_atoms})?; }}
                selected }}"
        )
    };
    let includes_local = references::variants(
        "_node_selector",
        selector.ty,
        "_selector",
        rep.shapes,
        |value, ty| match (ty, rep.shapes.list_element(ty), rep.shapes.get(ty)) {
            (Type::Atom, _, _) => format!("local_node_selector({value}).ok_or({not_atom})?"),
            (_, Some(None), _) => "false".into(),
            (_, Some(Some(element)), _) => scan(value, classify_element("_kind", element)),
            (_, _, Some(Shape::RecursiveList(element))) => scan(
                value,
                format!(
                    "match _kind {{
                    RecursiveItem::Leaf(_leaf) => {},
                    RecursiveItem::Branch(_) => None,
                }}",
                    classify_element("_leaf", *element)
                ),
            ),
            (_, _, Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. })) => {
                format!("return Err({not_all_atoms})")
            }
            _ => format!("return Err({invalid_input})"),
        },
    );
    format!(
        "if {includes_local} {{ List::from_array([\"nonode@nohost\"]) }} else {{ List::from_array([]) }}"
    )
}
