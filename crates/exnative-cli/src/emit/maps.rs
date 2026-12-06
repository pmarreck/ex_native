//! Native emission of the maps built-in functions lowered in
//! analysis/maps.rs. A union of map layouts dispatches on its variant, and
//! entries are widened to the result's layout where it is wider.

use super::equality::map_key_call;
use super::{
    Mapping, Representation, case, coerce, exception, expression, list_element, list_iteration,
    located_bif_error, map_keys, match_term_error, needs_clone, type_name,
};
use crate::analysis::{
    ExprKind, FunctionId, ListDomain, MapFieldAccess, MapPart, MapsOperation, MatchException, Type,
    TypedExpr,
};
use crate::shapes::Shape;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Each layout of a map value, in the order of its alternatives: the union
/// variant that holds it, if any, and its entry types, if it can have
/// entries.
type Layout = (Option<String>, Option<(Type, Type)>);

pub(super) fn get_required<'a>(
    lookup: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let ExprKind::MapGetRequired {
        map,
        key,
        key_first,
        layouts,
        missing,
        bad_map,
        actor_arguments,
    } = &lookup.kind
    else {
        unreachable!("required map lookup")
    };
    let shapes = representation.shapes;
    rust.push_str("{ ");
    let operands = if *key_first {
        [("_key", key), ("_map", map)]
    } else {
        [("_map", map), ("_key", key)]
    };
    for (name, value) in operands {
        write!(
            rust,
            "let {name}: {} = ",
            type_name(value.ty, representation)
        )
        .unwrap();
        expression(value, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
    let raise = |cause| {
        let error = located_bif_error(
            lookup,
            "map_get",
            cause,
            *actor_arguments,
            |arguments| {
                let element =
                    list_element(arguments, shapes).expect("BIF arguments have an element");
                let key = coerce("_key.clone()", key.ty, element, shapes);
                let map = coerce("_map.clone()", map.ty, element, shapes);
                format!("{key}, {map}")
            },
            representation,
        );
        format!("return Err({error})")
    };
    let visit = |member: Type, borrowed: &str, access: &Option<MapFieldAccess>| {
        if !matches!(
            shapes.get(member),
            Some(Shape::Map(..) | Shape::Struct { .. })
        ) {
            return raise(match_term_error(
                MatchException::BadMap,
                borrowed,
                member,
                bad_map.expect("invalid map layout recorded"),
                representation,
            ));
        }
        let pair = missing.expect("missing key layout recorded");
        let absent = raise(missing_key(
            key.ty,
            map.ty,
            (borrowed, member),
            "_map",
            pair,
            representation,
        ));
        if let Some(access) = access {
            let candidate = case::field_lookup(
                access,
                &format!("({borrowed})"),
                key.ty,
                lookup.ty,
                representation,
            );
            format!("match ({candidate}) {{ Some(value) => value, None => {absent} }}")
        } else {
            absent
        }
    };
    if let (Type::Shape(id), Some(Shape::Union(members))) = (map.ty, shapes.get(map.ty)) {
        rust.push_str("match &_map { ");
        for (index, &member) in members.iter().enumerate() {
            let arm = visit(member, "_member", &layouts[index]);
            write!(rust, "Shape{id}::V{index}(_member) => {arm}, ").unwrap();
        }
        rust.push_str("} ");
    } else {
        rust.push_str(&visit(map.ty, "&_map", &layouts[0]));
    }
    rust.push_str(" }");
}

pub(super) fn missing_key(
    key: Type,
    map: Type,
    (borrowed, member): (&str, Type),
    original: &str,
    pair: Type,
    representation: Representation<'_>,
) -> String {
    let payload = representation
        .match_exception_terms
        .binary_search(&pair)
        .ok()
        .map_or_else(|| "None".into(), |index| {
            format!("Some(Box::new(MatchExceptionTerm::V{index}(crate::ExnShared::new((_key.clone(), ({original}).clone())))))")
        });
    let hint = if key == Type::Atom {
        let keys = exception::atom_keys(borrowed, member, representation);
        format!("({keys}).map(|keys| (_key, keys))")
    } else {
        "None".into()
    };
    let key_text = case::value_text("&_key", key, representation);
    let map_text = case::value_text(&format!("&({original})"), map, representation);
    format!(
        "RuntimeError::MapLookup {{ key: {key_text}, map: {map_text}, map_is_valid: true, explicit: false, payload: {payload}, hint: {hint} }}"
    )
}

fn layouts(ty: Type, representation: Representation<'_>) -> Vec<Layout> {
    let shapes = representation.shapes;
    let entries = |member: Type| match shapes.get(member) {
        Some(Shape::Map(entries, _)) => *entries,
        Some(Shape::Struct { .. }) => None,
        _ => unreachable!("analysis admits only map layouts"),
    };
    match (ty, shapes.get(ty)) {
        (Type::Shape(id), Some(Shape::Union(members))) => members
            .iter()
            .enumerate()
            .map(|(index, &member)| (Some(format!("Shape{id}::V{index}")), entries(member)))
            .collect(),
        _ => vec![(None, entries(ty))],
    }
}

/// Emits a match of `value` over its layouts, binding each as `_layout`,
/// with the arm `body` writes. A single layout binds it directly.
fn dispatch(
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
fn contains(
    value: &str,
    layouts: &[Layout],
    key: &str,
    key_type: Type,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    let test = |map: &str, entries: Option<(Type, Type)>| match entries {
        Some((domain, _)) if shapes.map_keys_overlap(key_type, domain) => {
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
fn wrapped(layout: &Layout) -> String {
    match &layout.0 {
        Some(variant) => format!("{variant}(_layout)"),
        None => "_layout".into(),
    }
}

pub(super) fn maps<'a>(
    expr: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let ExprKind::Maps {
        operation,
        operands,
        tuples,
        domain,
    } = &expr.kind
    else {
        unreachable!("maps emission requires a maps expression")
    };
    let names: &[&str] = match operation {
        MapsOperation::List(_) => &["_map"],
        MapsOperation::Remove | MapsOperation::RemoveStructTag | MapsOperation::Take => {
            &["_key", "_map"]
        }
        MapsOperation::Merge | MapsOperation::Intersect => &["_map1", "_map2"],
        MapsOperation::FromKeys => &["_source", "_value"],
    };
    rust.push_str("{ ");
    for (name, operand) in names.iter().zip(operands) {
        write!(
            rust,
            "let {name}: {} = ",
            type_name(operand.ty, representation)
        )
        .unwrap();
        expression(operand, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
    let shapes = representation.shapes;
    match operation {
        MapsOperation::List(part) => {
            let Some(element) = shapes.list_element(expr.ty).flatten() else {
                rust.push_str("let _ = _map; List::from_array([]) }");
                return;
            };
            let members = shapes.alternatives(&operands[0].ty);
            rust.push_str("let mut _items = Vec::new(); ");
            dispatch(
                rust,
                "&_map",
                &layouts(operands[0].ty, representation),
                |rust, index, layout| {
                    if let Some(Shape::Struct { module, fields, .. }) = shapes.get(members[index]) {
                        let item = tuples[index].expect("a struct has at least its module tag");
                        let entries =
                            std::iter::once(("__struct__", format!("{module:?}"), Type::Atom))
                                .chain(fields.iter().enumerate().map(|(index, (name, ty))| {
                                    let clone = if needs_clone(*ty, representation) {
                                        ".clone()"
                                    } else {
                                        ""
                                    };
                                    (name.as_str(), format!("_layout.{index}{clone}"), *ty)
                                }));
                        for (key, value, value_ty) in entries {
                            let entry = match part {
                                MapPart::Keys => format!("{key:?}"),
                                MapPart::Values => coerce(&value, value_ty, item, shapes),
                                MapPart::Entries => {
                                    let Some(Shape::Tuple(fields)) = shapes.get(item) else {
                                        unreachable!("a map entry is a key and a value");
                                    };
                                    let value = coerce(&value, value_ty, fields[1], shapes);
                                    format!("crate::ExnShared::new(({key:?}, {value}))")
                                }
                            };
                            let entry = coerce(&entry, item, element, shapes);
                            write!(rust, "_items.push({entry}); ").unwrap();
                        }
                        return;
                    }
                    let Some((key, value)) = layout.1 else {
                        return;
                    };
                    let (item, item_ty) = match part {
                        MapPart::Entries => (
                            "crate::ExnShared::new(((*_k).clone(), (*_v).clone()))",
                            tuples[index].expect("each map layout with entries has an entry tuple"),
                        ),
                        MapPart::Keys => ("(*_k).clone()", key),
                        MapPart::Values => ("(*_v).clone()", value),
                    };
                    let item = coerce(item, item_ty, element, shapes);
                    write!(
                        rust,
                        "for (_k, _v) in _layout.iter() {{ _items.push({item}); }}"
                    )
                    .unwrap();
                },
            );
            rust.push_str("List::from_values(_items.into_iter()) }");
        }
        MapsOperation::Remove => {
            let key = operands[0].ty;
            dispatch(
                rust,
                "_map",
                &layouts(operands[1].ty, representation),
                |rust, _, layout| {
                    let wrap = wrapped(layout);
                    match layout.1 {
                        Some((domain, _)) if shapes.map_keys_overlap(key, domain) => {
                            let found = map_key_call(
                                "_layout",
                                "get",
                                "&_key",
                                key,
                                domain,
                                representation,
                            );
                            let remove = map_key_call(
                                "crate::ExnShared::make_mut(&mut _layout)",
                                "remove",
                                "&_key",
                                key,
                                domain,
                                representation,
                            );
                            write!(rust, "let mut _layout = _layout; if ({found}).is_some() {{ let _ = {remove}; }} {wrap}").unwrap();
                        }
                        _ => rust.push_str(&wrap),
                    }
                },
            );
            rust.push('}');
        }
        MapsOperation::RemoveStructTag => {
            let destination = super::map_fields(expr.ty, shapes);
            let source = operands[1].ty;
            let entries = |rust: &mut String, layout| {
                let Some(Shape::Struct { fields, .. }) = shapes.get(layout) else {
                    unreachable!("analysis validated the struct layouts")
                };
                write!(
                    rust,
                    "let mut _fields = NativeMap::with_capacity({}); ",
                    fields.len()
                )
                .unwrap();
                if let Some((_, storage)) = destination {
                    for (index, (name, ty)) in fields.iter().enumerate() {
                        let value =
                            coerce(&format!("_struct.{index}.clone()"), *ty, storage, shapes);
                        write!(rust, "_fields.insert({name:?}, {value}); ").unwrap();
                    }
                }
                rust.push_str("crate::ExnShared::new(_fields)");
            };
            if let (Type::Shape(id), Some(Shape::Union(members))) = (source, shapes.get(source)) {
                rust.push_str("match _map { ");
                for (index, &member) in members.iter().enumerate() {
                    write!(rust, "Shape{id}::V{index}(_struct) => {{ ").unwrap();
                    entries(rust, member);
                    rust.push_str(" }, ");
                }
                rust.push('}');
            } else {
                rust.push_str("let _struct = _map; ");
                entries(rust, source);
            }
            rust.push('}');
        }
        MapsOperation::Take => {
            let key = operands[0].ty;
            let missing = coerce("\"error\"", Type::Atom, expr.ty, shapes);
            let found_tuple = shapes
                .alternatives(&expr.ty)
                .iter()
                .copied()
                .find(|&member| matches!(shapes.get(member), Some(Shape::Tuple(_))));
            dispatch(
                rust,
                "_map",
                &layouts(operands[1].ty, representation),
                |rust, _, layout| {
                    let (Some(tuple), Some((domain, value))) = (found_tuple, layout.1) else {
                        write!(rust, "let _ = _layout; {missing}").unwrap();
                        return;
                    };
                    if !shapes.map_keys_overlap(key, domain) {
                        write!(rust, "let _ = _layout; {missing}").unwrap();
                        return;
                    }
                    let Some(Shape::Tuple(fields)) = shapes.get(tuple) else {
                        unreachable!("take finds a tuple")
                    };
                    let taken = coerce("_found", value, fields[0], shapes);
                    let pair = format!("crate::ExnShared::new(({taken}, {}))", wrapped(layout));
                    let found = coerce(&pair, tuple, expr.ty, shapes);
                    let lookup =
                        map_key_call("_layout", "get", "&_key", key, domain, representation);
                    let remove = map_key_call(
                        "crate::ExnShared::make_mut(&mut _layout)",
                        "remove",
                        "&_key",
                        key,
                        domain,
                        representation,
                    );
                    write!(rust, "let mut _layout = _layout; match ({lookup}).cloned() {{ Some(_found) => {{ let _ = {remove}; {found} }} None => {missing} }}").unwrap();
                },
            );
            rust.push('}');
        }
        MapsOperation::Merge => {
            let second = layouts(operands[1].ty, representation);
            if expr.ty == operands[0].ty && second.iter().all(|layout| layout.1.is_none()) {
                rust.push_str("let _ = _map2; _map1 }");
                return;
            }
            let Some(Shape::Map(Some((key, value)), _)) = shapes.get(expr.ty) else {
                unreachable!("a merge with entries has one map layout")
            };
            let (key, value) = (*key, *value);
            let create = map_keys::constructor(Some(key), None, representation);
            write!(rust, "let mut _entries = {create}; ").unwrap();
            for (name, layouts) in [
                ("&_map1", layouts(operands[0].ty, representation)),
                ("&_map2", second),
            ] {
                dispatch(rust, name, &layouts, |rust, _, layout| {
                    let Some((entry_key, entry_value)) = layout.1 else {
                        return;
                    };
                    let inserted_key = coerce("(*_k).clone()", entry_key, key, shapes);
                    let inserted_value = coerce("(*_v).clone()", entry_value, value, shapes);
                    write!(rust, "for (_k, _v) in _layout.iter() {{ _entries.insert({inserted_key}, {inserted_value}); }}").unwrap();
                });
            }
            rust.push_str("crate::ExnShared::new(_entries) }");
        }
        MapsOperation::Intersect => {
            let first = layouts(operands[0].ty, representation);
            dispatch(
                rust,
                "_map2",
                &layouts(operands[1].ty, representation),
                |rust, _, layout| {
                    let wrap = wrapped(layout);
                    let Some((key, _)) = layout.1 else {
                        write!(rust, "let _ = &_map1; {wrap}").unwrap();
                        return;
                    };
                    let present = contains("&_map1", &first, "_k", key, representation);
                    let create = map_keys::constructor(Some(key), None, representation);
                    write!(rust, "let mut _entries = {create}; for (_k, _v) in _layout.iter() {{ if {present} {{ _entries.insert((*_k).clone(), (*_v).clone()); }} }} let _layout = crate::ExnShared::new(_entries); {wrap}").unwrap();
                },
            );
            rust.push('}');
        }
        MapsOperation::FromKeys => {
            let Some(Shape::Map(Some((key, value)), _)) = shapes.get(expr.ty) else {
                rust.push_str(
                    "let _ = (_source, _value); crate::ExnShared::new(NativeMap::new()) }",
                );
                return;
            };
            let domain = domain.as_ref().expect("from_keys has a list domain");
            let element = match domain {
                ListDomain::Direct => shapes
                    .list_element(operands[0].ty)
                    .flatten()
                    .expect("a list of keys with entries has an element"),
                ListDomain::Union(element) => *element,
            };
            let inserted_key = coerce("_key", element, *key, shapes);
            let inserted_value = coerce("_value.clone()", operands[1].ty, *value, shapes);
            let create = map_keys::constructor(Some(*key), None, representation);
            write!(rust, "let mut _entries = {create}; for _key in ").unwrap();
            list_iteration(rust, operands[0].ty, domain, shapes);
            write!(rust, " {{ _entries.insert({inserted_key}, {inserted_value}); }} crate::ExnShared::new(_entries) }}").unwrap();
        }
    }
}

pub(super) fn fetch(
    rust: &mut String,
    map: Type,
    key: Type,
    hit: Type,
    result: Type,
    representation: Representation<'_>,
) {
    let shapes = representation.shapes;
    let Some(Shape::Tuple(fields)) = shapes.get(hit) else {
        unreachable!("a successful map lookup returns an ok tuple")
    };
    let missing = coerce("\"error\"", Type::Atom, result, shapes);
    dispatch(
        rust,
        "&_map",
        &layouts(map, representation),
        |rust, _, layout| {
            if let Some((domain, value)) = layout.1
                && shapes.map_keys_overlap(domain, key)
            {
                let search = map_key_call("_layout", "get", "&_key", key, domain, representation);
                let value = coerce("(*_value).clone()", value, fields[1], shapes);
                let found = coerce(
                    &format!("crate::ExnShared::new((\"ok\", {value}))"),
                    hit,
                    result,
                    shapes,
                );
                write!(
                    rust,
                    "match ({search}) {{ Some(_value) => {found}, None => {missing} }}"
                )
                .unwrap();
            } else {
                rust.push_str(&missing);
            }
        },
    );
}
