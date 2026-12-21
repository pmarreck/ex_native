//! Map layouts and dispatch across unions of map and struct values.

use super::{Representation, map_key_call};
use crate::analysis::Type;
use crate::shapes::{Repr, Shape};
use std::fmt::Write as _;

/// Each layout of a map value, in the order of its alternatives: the union
/// variant that holds it, if any, and its entry types, if it can have
/// entries.
pub(super) type Layout = (Option<String>, Option<(Type, Type)>);

pub(super) fn layouts(ty: Type, representation: Representation<'_>) -> Vec<Layout> {
    let shapes = representation.shapes;
    let entries = |member: Type| match shapes.get(member) {
        Some(Shape::Map(entries, _)) => *entries,
        Some(Shape::Struct { .. }) => None,
        _ => unreachable!("analysis admits only map layouts"),
    };
    match shapes.layout(ty) {
        (Repr::Shape(id), Some(Shape::Union(members))) => members
            .iter()
            .enumerate()
            .map(|(index, &member)| (Some(format!("Shape{id}::V{index}")), entries(member)))
            .collect(),
        _ => vec![(None, entries(ty))],
    }
}

/// Emits a match of `value` over its layouts, binding each as `_layout`,
/// with the arm `body` writes. A single layout binds it directly.
pub(super) fn dispatch(
    rust: &mut String,
    value: &str,
    layouts: &[Layout],
    mut body: impl FnMut(&mut String, usize, &Layout),
) {
    if let [layout @ (None, _)] = layouts {
        write!(rust, "{{ let _layout = {value}; ").unwrap();
        body(rust, 0, layout);
        rust.push_str(" } ");
        return;
    }
    write!(rust, "match {value} {{ ").unwrap();
    for (index, layout) in layouts.iter().enumerate() {
        let variant = layout.0.as_deref().expect("a union layout has a variant");
        write!(rust, "{variant}(_layout) => {{ ").unwrap();
        body(rust, index, layout);
        rust.push_str(" }, ");
    }
    rust.push_str("} ");
}

/// Whether the map `value`, of the given layouts, holds the key `key`, a
/// reference to a value of type `key_type`.
pub(super) fn contains(
    value: &str,
    layouts: &[Layout],
    key: &str,
    key_type: Type,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    let test = |map: &str, entries: Option<(Type, Type)>| match entries {
        Some((domain, _)) if shapes.map_key_layouts_overlap(key_type, domain) => {
            format!(
                "({}).is_some()",
                map_key_call(map, "get", key, key_type, domain, representation)
            )
        }
        _ => "false".into(),
    };
    if let [(None, entries)] = layouts {
        return test(value, *entries);
    }
    let mut arms = format!("match {value} {{ ");
    for (variant, entries) in layouts {
        let variant = variant.as_deref().expect("a union layout has a variant");
        write!(
            arms,
            "{variant}(_member) => {}, ",
            test("_member", *entries)
        )
        .unwrap();
    }
    arms.push('}');
    arms
}

/// `_layout` rewrapped in its union variant, when it has one.
pub(super) fn wrapped(layout: &Layout) -> String {
    match &layout.0 {
        Some(variant) => format!("{variant}(_layout)"),
        None => "_layout".into(),
    }
}
