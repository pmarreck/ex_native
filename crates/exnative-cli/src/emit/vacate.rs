//! Takes a field out of a value that gives it up (moves/fields.rs).

use super::moves::{Field, Vacated};
use super::{Representation, equality, map_fields, map_keys};
use crate::analysis::Type;
use crate::shapes::Shape;

/// Code that empties a field of a variable, unless something else holds the
/// value. Then the value keeps it, and whoever adds to the field copies it.
pub(super) fn field(vacated: &Vacated, representation: Representation<'_>) -> String {
    code(vacated, representation).unwrap_or_default()
}

fn code(vacated: &Vacated, representation: Representation<'_>) -> Option<String> {
    let Vacated { place, ty, field } = vacated;
    let ty = *ty;
    let name = place.map_or_else(
        || "_for_accumulator".to_owned(),
        |binding| format!("v{binding}"),
    );
    let shapes = representation.shapes;
    let (slot, assign) = match (shapes.get(ty)?, field) {
        (Shape::Tuple(fields), Field::Element(index)) => {
            (*fields.get(*index)?, format!("_fields.{index} = "))
        }
        (Shape::Struct { fields, .. }, Field::Name(name)) => {
            let index = fields.binary_search_by(|(field, _)| field.cmp(name)).ok()?;
            (fields[index].1, format!("_fields.{index} = "))
        }
        (Shape::Map(..), Field::Name(name)) => {
            let (domain, slot) = map_fields(ty, shapes)?;
            let key = format!("&{name:?}");
            let entry = equality::map_key_call(
                "_fields",
                "get_mut",
                &key,
                Type::ATOM,
                domain,
                representation,
            );
            (
                slot,
                format!("if let Some(_entry) = ({entry}) {{ *_entry = "),
            )
        }
        _ => return None,
    };
    let end = if matches!(shapes.get(ty), Some(Shape::Map(..))) {
        "; }"
    } else {
        ";"
    };
    let empty = empty(slot, representation)?;
    Some(format!(
        "if let Some(_fields) = crate::ExnShared::get_mut(&mut {name}) {{ {assign}{empty}{end} }} "
    ))
}

/// A value of a type that costs little and holds nothing.
fn empty(ty: Type, representation: Representation<'_>) -> Option<String> {
    let shapes = representation.shapes;
    let members = shapes.alternatives(&ty);
    if representation.owned_binary && members.iter().any(|member| matches!(member, Type::Binary)) {
        return Some(shapes.convert("Binary::Literal(&[])", Type::Binary, ty));
    }
    let map = members
        .iter()
        .copied()
        .find(|member| matches!(shapes.get(*member), Some(Shape::Map(Some(_), _))))?;
    let key = map_fields(map, shapes).map(|(key, _)| key);
    let entries = map_keys::constructor(key, None, representation);
    Some(shapes.convert(&format!("crate::ExnShared::new({entries})"), map, ty))
}
