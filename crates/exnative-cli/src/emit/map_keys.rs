use super::Representation;
use crate::analysis::Type;
use crate::shapes::Repr;
use crate::shapes::Shape;
use std::collections::BTreeSet;
use std::fmt::Write as _;

pub(super) fn storage_type(key: Type, representation: Representation<'_>) -> &'static str {
    if representation.shapes.uses_encoded_keys(key) {
        "EncodedKeyMap"
    } else {
        "NativeMap"
    }
}

pub(super) fn constructor(
    key: Option<Type>,
    capacity: Option<&str>,
    representation: Representation<'_>,
) -> String {
    if let Some(key) = key
        && representation.shapes.uses_encoded_keys(key)
    {
        let encoder = encoder(key, representation);
        let capacity = capacity.unwrap_or("0");
        return format!("EncodedKeyMap::with_capacity({capacity}, {encoder})");
    }
    match capacity {
        Some(capacity) => format!("NativeMap::with_capacity({capacity})"),
        None => "NativeMap::new()".into(),
    }
}

pub(super) fn identity(value: &str, ty: Type, representation: Representation<'_>) -> String {
    let encoder = encoder(ty, representation);
    let ty = representation.rust_type(ty);
    format!("KeyEncoding::of::<{ty}>({value}, {encoder})")
}

fn encoder(ty: Type, representation: Representation<'_>) -> String {
    if let Repr::Shape(id) = representation.shapes.repr(ty) {
        return format!("encode_map_key_{id}");
    }
    format!(
        "|value, encoding| {{ {} }}",
        append("value", ty, representation)
    )
}

pub(super) fn encoder_id(identifier: &str) -> Option<usize> {
    identifier.strip_prefix("encode_map_key_")?.parse().ok()
}

pub(super) fn emit_encoders(
    rust: &mut String,
    mut pending: Vec<usize>,
    representation: Representation<'_>,
) {
    let mut emitted = BTreeSet::new();
    while let Some(id) = pending.pop() {
        if !emitted.insert(id) {
            continue;
        }
        let ty = representation.shapes.witness(id);
        let body = encode_shape(ty, representation);
        pending.extend(super::rust_identifiers(&body).filter_map(encoder_id));
        writeln!(
            rust,
            "fn encode_map_key_{id}(value: &Shape{id}, encoding: &mut KeyEncoding) {{ {body} }}"
        )
        .unwrap();
    }
}

fn append(value: &str, ty: Type, representation: Representation<'_>) -> String {
    match representation.shapes.repr(ty) {
        Repr::Atom => format!("encoding.atom({value});"),
        Repr::Integer if representation.bigint => format!(
            "match {value} {{ Integer::Small(number) => encoding.integer(*number), Integer::Big(number) => {{ let number = number.as_ref(); if let Ok(small) = i64::try_from(number) {{ encoding.integer(small); }} else {{ let negative = number < &IBig::from(0); encoding.big_integer(negative, &number.unsigned_abs().to_le_bytes()); }} }} }}"
        ),
        Repr::Integer => format!("encoding.integer(*({value}));"),
        Repr::Float => format!("encoding.float(({value}).0);"),
        Repr::Binary => {
            let bytes = if representation.owned_binary {
                format!("({value}).as_bytes()")
            } else {
                format!("*({value})")
            };
            format!(
                "{{ let bytes = {bytes}; encoding.bits(bytes.len() * 8, bytes.iter().copied()); }}"
            )
        }
        Repr::Bitstring => format!(
            "{{ let bits = ({value}).bit_view(); let length = bits.bit_length(); encoding.bits(length, (0..length).step_by(8).map(|offset| {{ let width = (length - offset).min(8); (bits.chunk(offset, width) as u8) << (8 - width) }})); }}"
        ),
        Repr::BinaryList => {
            let item = append("item", Type::Binary, representation);
            format!("for item in ({value}).iter() {{ encoding.cons(); {item} }} encoding.nil();")
        }
        Repr::Shape(id) => format!("encode_map_key_{id}({value}, encoding);"),
    }
}

fn encode_shape(ty: Type, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    if let Some(body) = shapes.recursive_map_body(ty) {
        return append("&value.0", body, representation);
    }
    match shapes.get(ty).expect("encoded map key is a shape") {
        Shape::Union(members) => {
            let name = representation.rust_type(ty);
            let mut body = String::from("match value { ");
            for (index, &member) in members.iter().enumerate() {
                let member = append("member", member, representation);
                write!(body, "{name}::V{index}(member) => {{ {member} }}, ").unwrap();
            }
            body.push('}');
            body
        }
        Shape::Tuple(fields) => {
            let mut body = format!("encoding.tuple({}); ", fields.len());
            for (index, &field) in fields.iter().enumerate() {
                body.push_str(&append(&format!("&value.{index}"), field, representation));
            }
            body
        }
        Shape::List(None) => "let _ = value; encoding.nil();".into(),
        Shape::List(Some(element)) | Shape::ListPrefix { element, .. } => {
            let item = append("item", *element, representation);
            format!("for item in value.iter() {{ encoding.cons(); {item} }} encoding.nil();")
        }
        Shape::RecursiveList(element) => {
            let leaf = append("leaf", *element, representation);
            format!(
                "let mut pending = vec![value.iter()]; while let Some(items) = pending.last_mut() {{ match items.next() {{ Some(RecursiveItem::Leaf(leaf)) => {{ encoding.cons(); {leaf} }} Some(RecursiveItem::Branch(branch)) => {{ encoding.cons(); pending.push(branch.iter()); }} None => {{ encoding.nil(); pending.pop(); }} }} }}"
            )
        }
        Shape::ImproperCons { head, tail } => {
            let head = append("&value.0", *head, representation);
            let tail = append("&value.1", *tail, representation);
            format!("encoding.cons(); {head} {tail}")
        }
        Shape::ImproperList { item, terminal } => {
            let item = append("item", *item, representation);
            let terminal = append("&value.1", *terminal, representation);
            format!("for item in value.0.iter() {{ encoding.cons(); {item} }} {terminal}")
        }
        Shape::Map(None, _) => "let _ = value; encoding.map(Vec::new());".into(),
        Shape::Map(Some((key, item)), _) => {
            let key = append("key", *key, representation);
            let item = append("item", *item, representation);
            format!(
                "let entries = value.iter().map(|(key, item)| {{
                    let key = {{ let mut bytes = KeyEncoding::default(); let encoding = &mut bytes; {key} bytes.0 }};
                    let item = {{ let mut bytes = KeyEncoding::default(); let encoding = &mut bytes; {item} bytes.0 }};
                    (key, item)
                }}).collect();
                encoding.map(entries);"
            )
        }
        Shape::Function {
            id,
            remote: true,
            module_atom: Some(module),
        } => format!(
            "let _ = value; encoding.external_function({module:?}, {:?}, {});",
            id.name, id.arity
        ),
        Shape::ActorPid => "encoding.local_pid(value.runtime, value.process);".into(),
        Shape::ActorReference => "encoding.actor_reference(value.identity());".into(),
        Shape::BinaryPatternReference => {
            "encoding.compiled_pattern_reference(value.identity());".into()
        }
        _ => unreachable!("analysis admits only encodable map keys"),
    }
}
