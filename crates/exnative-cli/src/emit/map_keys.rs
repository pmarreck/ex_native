use super::Representation;
use crate::analysis::{ExprKind, Type, TypedExpr};
use crate::map_order::MapOrder;
use crate::shapes::Repr;
use crate::shapes::Shape;
use std::collections::{BTreeMap, BTreeSet};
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

/// The indices of a literal's entries in the order in which a small map stores them, if
/// all keys are different atoms or different integers that are known here.
pub(super) fn literal_order(
    entries: &[(TypedExpr, TypedExpr)],
    key: Type,
    representation: Representation<'_>,
) -> Option<Vec<usize>> {
    // The number that a map searches without an index: SCAN_LIMIT in runtime/map.rs
    const LONGEST: usize = 16;
    if entries.is_empty()
        || entries.len() > LONGEST
        || representation.map_order == MapOrder::Hash
        || representation.shapes.uses_encoded_keys(key)
    {
        return None;
    }
    let mut order = BTreeMap::new();
    for (index, (key, _)) in entries.iter().enumerate() {
        let key = match &key.kind {
            ExprKind::Atom(name) => (0, name.as_str()),
            ExprKind::Integer(number) => (*number, ""),
            _ => return None,
        };
        if order.insert(key, index).is_some() {
            return None;
        }
    }
    let kinds = |kind: fn(&ExprKind) -> bool| entries.iter().all(|(key, _)| kind(&key.kind));
    if !kinds(|key| matches!(key, ExprKind::Atom(_)))
        && !kinds(|key| matches!(key, ExprKind::Integer(_)))
    {
        return None;
    }
    if representation.map_order == MapOrder::Insertion {
        return Some((0..entries.len()).collect());
    }
    Some(order.into_values().collect())
}

/// The order of the types of map keys, where the runtime cannot have it: that of encoded
/// keys is in map_key.rs, and that of atoms and tuples in map_by_key.rs. A program can
/// use a map without naming its type, so this looks at all maps, and leaves out the types
/// that the program does not define.
pub(super) fn orders(defines: impl Fn(&str) -> bool, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    let mut orders = BTreeMap::new();
    if representation.map_order != MapOrder::Canonical {
        return String::new();
    }
    let mut pending = Vec::new();
    let mut seen = BTreeSet::new();
    for (_, shape) in shapes.iter() {
        if let Shape::Map(Some((key, _)), _) = shape
            && !shapes.uses_encoded_keys(*key)
        {
            pending.push(*key);
        }
    }
    while let Some(ty) = pending.pop() {
        if !seen.insert(shapes.repr(ty)) {
            continue;
        }
        match shapes.get(ty) {
            Some(Shape::Tuple(fields)) => {
                pending.extend(fields);
                continue;
            }
            Some(Shape::Union(members)) => pending.extend(members),
            _ if ty.is_float() || ty.is_binary() => {}
            _ if matches!(ty, Type::Integer) && representation.bigint => {}
            _ => continue,
        }
        let name = representation.rust_type(ty);
        if name.starts_with('&') || defines(&name) {
            orders.insert(name, super::case::map_key_order(ty, ty, representation));
        }
    }
    let mut rust = String::new();
    for (ty, order) in orders {
        writeln!(
            rust,
            "impl typed_map::TermOrder for {ty} {{ fn term_cmp(&self, _right: &Self) -> std::cmp::Ordering {{ let _left = self; {order} }} }}"
        )
        .unwrap();
    }
    rust
}

fn append(value: &str, ty: Type, representation: Representation<'_>) -> String {
    match representation.shapes.repr(ty) {
        Repr::Atom => format!("encoding.atom({value});"),
        Repr::Integer if representation.bigint => format!(
            "match {value} {{ Integer::Small(number) => encoding.encode_integer(*number), Integer::Big(number) => {{ let number = number.as_ref(); if let Ok(small) = i64::try_from(number) {{ encoding.encode_integer(small); }} else {{ let negative = number < &IBig::from(0); encoding.encode_big_integer(negative, &integer_magnitude(number).to_le_bytes()); }} }} }}"
        ),
        Repr::Integer => format!("encoding.encode_integer(*({value}));"),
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
            "{{ let bits = ({value}).bit_view(); let length = bits.bits; encoding.bits(length, (0..length).step_by(8).map(|offset| {{ let width = (length - offset).min(8); (bits.chunk(offset, width) as u8) << (8 - width) }})); }}"
        ),
        Repr::BinaryList => {
            let item = append("item", Type::Binary, representation);
            format!(
                "for item in ({value}).iter() {{ encoding.encode_cons(); {item} }} encoding.nil();"
            )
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
            format!("for item in value.iter() {{ encoding.encode_cons(); {item} }} encoding.nil();")
        }
        Shape::RecursiveList(element) => {
            let leaf = append("leaf", *element, representation);
            format!(
                "let mut pending = vec![value.iter()]; while let Some(items) = pending.last_mut() {{ match items.next() {{ Some(RecursiveItem::Leaf(leaf)) => {{ encoding.encode_cons(); {leaf} }} Some(RecursiveItem::Branch(branch)) => {{ encoding.encode_cons(); pending.push(branch.iter()); }} None => {{ encoding.nil(); pending.pop(); }} }} }}"
            )
        }
        Shape::ImproperCons { head, tail } => {
            let head = append("&value.0", *head, representation);
            let tail = append("&value.1", *tail, representation);
            format!("encoding.encode_cons(); {head} {tail}")
        }
        Shape::ImproperList { item, terminal } => {
            let item = append("item", *item, representation);
            let terminal = append("&value.1", *terminal, representation);
            format!("for item in value.0.iter() {{ encoding.encode_cons(); {item} }} {terminal}")
        }
        Shape::Map(None, _) => "let _ = value; encoding.encode_map(Vec::new());".into(),
        Shape::Map(Some((key, item)), _) => {
            let key = append("key", *key, representation);
            let item = append("item", *item, representation);
            format!(
                "let entries = value.unordered().map(|(key, item)| {{
                    let key = {{ let mut bytes = KeyEncoding::default(); let encoding = &mut bytes; {key} bytes.0 }};
                    let item = {{ let mut bytes = KeyEncoding::default(); let encoding = &mut bytes; {item} bytes.0 }};
                    (key, item)
                }}).collect();
                encoding.encode_map(entries);"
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
        Shape::ActorReference => "encoding.actor_reference(value.reference_identity());".into(),
        Shape::BinaryPatternReference => {
            "encoding.compiled_pattern_reference(value.identity());".into()
        }
        _ => unreachable!("analysis admits only encodable map keys"),
    }
}
