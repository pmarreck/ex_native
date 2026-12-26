use super::Representation;
use crate::analysis::{EtfSchema, Type};
use crate::shapes::Repr;
use crate::shapes::Shape;
use std::fmt::Write;

pub(super) fn decode(schema: &EtfSchema, representation: Representation<'_>) -> String {
    match schema {
        EtfSchema::Int64 if representation.bigint => "Integer::Small(_wire.integer()?)".into(),
        EtfSchema::Int64 => "_wire.integer()?".into(),
        EtfSchema::Integer => "match _wire.integer_payload()? { etf_runtime::IntegerPayload::Small(value) => Integer::Small(value), etf_runtime::IntegerPayload::Big { digits, negative } => { let value = IBig::from(ibig::UBig::from_le_bytes(digits)); Integer::normalize(if negative { -value } else { value }) } }".into(),
        EtfSchema::Binary => "Binary::from_buffer(_wire.binary()?.to_vec())".into(),
        EtfSchema::Atom(allowed) => format!("_wire.declared_atom(&{allowed:?})?"),
        EtfSchema::Tuple(fields) => {
            let mut result = format!("{{ _wire.expect_tuple({})?; crate::ExnShared::new((", fields.len());
            for field in fields {
                write!(result, "{}, ", decode(field, representation)).unwrap();
            }
            result.push_str(")) }");
            result
        }
        EtfSchema::List(element) => {
            let from_byte = match (element.as_ref(), representation.bigint) {
                (EtfSchema::Int64 | EtfSchema::Integer, true) => "Some(|byte| Integer::Small(i64::from(byte)))",
                (EtfSchema::Int64, false) => "Some(i64::from)",
                _ => "None",
            };
            let element = decode(element, representation);
            format!("List::from_values(_wire.list(|_wire| Ok({element}), {from_byte})?.into_iter())")
        }
        EtfSchema::Map { key, key_type, value } => {
            let key = decode(key, representation);
            let value = decode(value, representation);
            let create = super::map_keys::constructor(Some(*key_type), None, representation);
            format!("{{ let mut map = {create}; for _ in 0.._wire.map_arity()? {{ let key = {key}; let value = {value}; if map.insert(key, value).is_some() {{ return Err(etf_runtime::invalid(\"duplicate map key\")); }} }} crate::ExnShared::new(map) }}")
        }
    }
}

pub(super) fn encode(rust: &mut String, value: &str, ty: Type, representation: Representation<'_>) {
    let shapes = representation.shapes;
    if let Some(element) = shapes.list_element(ty) {
        if let Some(element) = element {
            write!(rust, "if ({value}).len() == 0 {{ _etf_reply.push(106); }} else {{ etf_runtime::append_arity(_etf_reply, 108, ({value}).len())?; for item in ({value}).iter() {{ ").unwrap();
            encode(rust, "item", element, representation);
            rust.push_str("} _etf_reply.push(106); } ");
        } else {
            rust.push_str("_etf_reply.push(106); ");
        }
    } else {
        match shapes.layout(ty) {
            (Repr::Integer, _) if representation.bigint => {
                write!(rust, "match {value} {{ Integer::Small(value) => etf_runtime::append_integer(_etf_reply, *value), Integer::Big(value) => {{ let negative = value.as_ref() < &IBig::from(0); etf_runtime::append_big_integer(_etf_reply, &integer_magnitude(value.as_ref()).to_le_bytes(), negative)?; }} }} ").unwrap();
            }
            (Repr::Integer, _) => write!(
                rust,
                "etf_runtime::append_integer(_etf_reply, *({value})); "
            )
            .unwrap(),
            (Repr::Binary, _) if representation.owned_binary => {
                write!(
                    rust,
                    "etf_runtime::append_binary(_etf_reply, ({value}).as_bytes())?; "
                )
                .unwrap();
            }
            (Repr::Binary, _) => {
                write!(rust, "etf_runtime::append_binary(_etf_reply, {value})?; ").unwrap()
            }
            (Repr::Atom, _) => {
                write!(rust, "etf_runtime::append_atom(_etf_reply, {value})?; ").unwrap()
            }
            (_, Some(Shape::Tuple(fields))) => {
                write!(
                    rust,
                    "etf_runtime::append_tuple(_etf_reply, {})?; ",
                    fields.len()
                )
                .unwrap();
                for (index, &field) in fields.iter().enumerate() {
                    encode(rust, &format!("&({value}).{index}"), field, representation);
                }
            }
            (_, Some(Shape::Map(Some((key, item)), _))) => {
                write!(rust, "etf_runtime::append_arity(_etf_reply, 116, ({value}).len())?; for (key, item) in ({value}).iter() {{ ").unwrap();
                encode(rust, "key", *key, representation);
                encode(rust, "item", *item, representation);
                rust.push_str("} ");
            }
            (_, Some(Shape::Map(None, _))) => {
                rust.push_str("etf_runtime::append_arity(_etf_reply, 116, 0)?; ")
            }
            (Repr::Shape(id), Some(Shape::Union(members))) => {
                write!(rust, "match {value} {{ ").unwrap();
                for (index, &member) in members.iter().enumerate() {
                    write!(rust, "Shape{id}::V{index}(member) => {{ ").unwrap();
                    encode(rust, "member", member, representation);
                    rust.push_str("}, ");
                }
                rust.push_str("} ");
            }
            _ => unreachable!("serializable ETF return layout"),
        }
    }
    rust.push_str("etf_runtime::check_reply_length(_etf_reply)?; ");
}
