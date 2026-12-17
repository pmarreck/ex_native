use super::{Representation, Shape, Type, map_keys};
use crate::shapes::Repr;
use std::fmt::Write;

pub(super) fn decode(term: &str, ty: Type, rep: Representation<'_>) -> String {
    let body = match rep.shapes.layout(ty) {
        (Repr::Atom, _) => "let name = std::str::from_utf8(ets_atom_name(term)?).ok()?;
             parse_charlist_atom(Some(name.chars().collect()), true).ok()"
            .into(),
        (Repr::Integer, _) if rep.bigint => "let mut bytes = &term[1..];
             match term[0] {
                 KEY_INTEGER => Some(Integer::Small(ets_small_int(&mut bytes))),
                 KEY_BIG_INTEGER => {
                     let negative = key_bytes(&mut bytes, 1)[0] != 0;
                     let length = key_length(&mut bytes);
                     let magnitude = IBig::from(ibig::UBig::from_le_bytes(
                         key_bytes(&mut bytes, length),
                     ));
                     Some(Integer::normalize(if negative { -magnitude } else { magnitude }))
                 }
                 _ => None,
             }"
        .into(),
        (Repr::Integer, _) => {
            "(term[0] == KEY_INTEGER).then(|| ets_small_int(&mut &term[1..]))".into()
        }
        (Repr::Float, _) => {
            "(term[0] == KEY_FLOAT).then(|| Float(u64::from_le_bytes(key_word(&mut &term[1..]))))"
                .into()
        }
        (Repr::Binary, _) => "if term[0] != KEY_BITS { return None; }
             let mut bytes = &term[1..];
             let width = key_length(&mut bytes);
             (width % 8 == 0).then(|| Binary::from_buffer(bytes.to_vec()))"
            .into(),
        (_, Some(Shape::ActorPid)) => "(term[0] == KEY_LOCAL_PID).then(|| {
                 let [runtime, process] = ets_identity(&mut &term[1..]);
                 actor_runtime::ActorId { runtime, process }
             })"
        .into(),
        (_, Some(Shape::ActorReference)) => "(term[0] == KEY_ACTOR_REFERENCE).then(|| {
                 actor_runtime::ActorReference::from_identity(ets_identity(&mut &term[1..]))
             })"
        .into(),
        (Repr::Shape(id), Some(Shape::Union(members))) => {
            let mut options = String::new();
            for (index, &member) in members.iter().enumerate() {
                let value = decode("term", member, rep);
                write!(
                    options,
                    "if let Some(value) = {value} {{ return Some(Shape{id}::V{index}(value)); }} "
                )
                .unwrap();
            }
            options.push_str("None");
            options
        }
        (_, Some(Shape::Tuple(fields))) => {
            let mut tuple = format!(
                "let fields = ets_spec_tuple(term).ok()?;
                 if fields.len() != {} {{ return None; }}
                 Some(crate::ExnShared::new((",
                fields.len()
            );
            for (index, &field) in fields.iter().enumerate() {
                write!(
                    tuple,
                    "{}?, ",
                    decode(&format!("fields[{index}]"), field, rep)
                )
                .unwrap();
            }
            tuple.push_str(")))");
            tuple
        }
        (_, Some(Shape::List(None))) => {
            "(term[0] == KEY_NIL).then_some(List::from_array([]))".into()
        }
        (_, Some(Shape::List(Some(element)))) => {
            let element = decode("item", *element, rep);
            format!(
                "let values = ets_spec_list(term).ok()?.into_iter()
                    .map(|item| {element}).collect::<Option<Vec<_>>>()?;
                 Some(List::from_values(values.into_iter()))"
            )
        }
        (_, Some(Shape::Map(fields, _))) => {
            let map = map_keys::constructor(fields.map(|(key, _)| key), None, rep);
            let entries = if let Some((key, value)) = fields {
                let key = decode("strip_first_ets_term(&mut bytes)", *key, rep);
                let value = decode("strip_first_ets_term(&mut bytes)", *value, rep);
                format!(
                    "let mut map = {map};
                     for _ in 0..size {{ map.insert({key}?, {value}?); }}
                     Some(crate::ExnShared::new(map))"
                )
            } else {
                format!("(size == 0).then(|| crate::ExnShared::new({map}))")
            };
            format!(
                "let mut bytes = term;
                 let EtsTermHead::Map(size) = ets_term_head(&mut bytes) else {{ return None; }};
                 {entries}"
            )
        }
        _ => unreachable!("ETS projections have a decodable type"),
    };
    let result = rep.rust_type(ty);
    format!("((|term: &[u8]| -> Option<{result}> {{ {body} }})({term}))")
}
