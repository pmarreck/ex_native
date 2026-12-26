//! Whether a field has its default, as `==` of Elixir decides, for the
//! optional fields of a derived Inspect.
use super::Representation;
use crate::analysis::Type;
use crate::shapes::{Repr, Shape};
use crate::wire::DefaultValue;

/// A condition on `place`, a reference to a value of type `ty`: `true` or
/// `false` if the type decides it.
pub(super) fn equals(
    place: &str,
    ty: Type,
    default: &DefaultValue,
    representation: Representation<'_>,
) -> String {
    let ty = representation.shapes.recursive_map_body(ty).unwrap_or(ty);
    let never = || "false".to_owned();
    match (representation.shapes.repr(ty), default) {
        (Repr::Atom, DefaultValue::Atom(atom)) => format!("*({place}) == {atom:?}"),
        (Repr::Integer, DefaultValue::Integer(value)) => {
            if representation.bigint {
                format!("matches!({place}, Integer::Small({value}))")
            } else {
                format!("*({place}) == {value}")
            }
        }
        (Repr::Integer, DefaultValue::Float(value)) => match whole(*value) {
            Some(value) => equals(place, ty, &DefaultValue::Integer(value), representation),
            None => never(),
        },
        (Repr::Float, DefaultValue::Float(value)) => {
            format!("f64::from_bits(({place}).0) == {value:?}")
        }
        (Repr::Float, DefaultValue::Integer(value)) => {
            let float = *value as f64;
            if whole(float) == Some(*value) {
                equals(place, ty, &DefaultValue::Float(float), representation)
            } else {
                never()
            }
        }
        (Repr::Binary, DefaultValue::Binary(bytes)) => {
            let value = if representation.owned_binary {
                format!("({place}).as_bytes()")
            } else {
                format!("*({place})")
            };
            format!("{value} == b\"{}\"", bytes.escape_ascii())
        }
        (Repr::BinaryList, DefaultValue::List(values)) => list(place, values, |item, value| {
            equals(item, Type::Binary, value, representation)
        }),
        (Repr::Shape(id), default) => {
            let shape = representation.shapes.get(ty).expect("interned field type");
            match (shape, default) {
                (Shape::Union(members), default) => {
                    let arms: String = members
                        .iter()
                        .enumerate()
                        .map(|(index, member)| {
                            let member = equals("_member", *member, default, representation);
                            format!("Shape{id}::V{index}(_member) => {member}, ")
                        })
                        .collect();
                    format!("match {place} {{ {arms}}}")
                }
                (Shape::Tuple(fields), DefaultValue::Tuple(values))
                    if fields.len() == values.len() =>
                {
                    all(fields
                        .iter()
                        .zip(values)
                        .enumerate()
                        .map(|(index, (field, value))| {
                            let place = format!("&({place}).{index}");
                            equals(&place, *field, value, representation)
                        }))
                }
                (Shape::List(None), DefaultValue::List(values)) => values.is_empty().to_string(),
                (
                    Shape::List(Some(element)) | Shape::ListPrefix { element, .. },
                    DefaultValue::List(values),
                ) => list(place, values, |item, value| {
                    equals(item, *element, value, representation)
                }),
                (Shape::RecursiveList(leaf), DefaultValue::List(values)) => {
                    list(place, values, |item, value| {
                        let leaf = equals("_leaf", *leaf, value, representation);
                        // The branch has the type of the list itself.
                        let branch = match value {
                            DefaultValue::List(_) => equals("_branch", ty, value, representation),
                            _ => never(),
                        };
                        format!(
                            "match {item} {{ RecursiveItem::Leaf(_leaf) => {leaf}, RecursiveItem::Branch(_branch) => {branch} }}"
                        )
                    })
                }
                (Shape::ImproperCons { .. }, DefaultValue::List(values)) => {
                    let (heads, tail) = representation.shapes.cons_prefix(ty);
                    if values.len() < heads.len() {
                        return never();
                    }
                    let (first, rest) = values.split_at(heads.len());
                    let rest = DefaultValue::List(rest.to_vec());
                    let last = format!("&({place}){}", ".1".repeat(heads.len()));
                    all(heads
                        .iter()
                        .zip(first)
                        .enumerate()
                        .map(|(index, (&head, value))| {
                            let place = format!("&({place}){}.0", ".1".repeat(index));
                            equals(&place, head, value, representation)
                        })
                        .chain([equals(&last, tail, &rest, representation)]))
                }
                (Shape::Map(None, _), DefaultValue::EmptyMap) => "true".to_owned(),
                (Shape::Map(Some(_), _), DefaultValue::EmptyMap) => {
                    format!("({place}).iter().next().is_none()")
                }
                _ => never(),
            }
        }
        _ => never(),
    }
}

fn list(
    place: &str,
    values: &[DefaultValue],
    equals: impl Fn(&str, &DefaultValue) -> String,
) -> String {
    let items = values.iter().map(|value| {
        format!(
            "_items.next().is_some_and(|_item| {})",
            equals("_item", value)
        )
    });
    let conditions = all(items.chain(["_items.next().is_none()".to_owned()]));
    format!("{{ let mut _items = ({place}).iter(); {conditions} }}")
}

fn all(conditions: impl Iterator<Item = String>) -> String {
    let conditions: Vec<_> = conditions.filter(|condition| condition != "true").collect();
    if conditions.iter().any(|condition| condition == "false") {
        "false".to_owned()
    } else if conditions.is_empty() {
        "true".to_owned()
    } else {
        conditions
            .iter()
            .map(|condition| format!("({condition})"))
            .collect::<Vec<_>>()
            .join(" && ")
    }
}

/// The integer that a float equals.
fn whole(value: f64) -> Option<i64> {
    let limit = -(i64::MIN as f64);
    (value.fract() == 0.0 && (-limit..limit).contains(&value)).then_some(value as i64)
}
