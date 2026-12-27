//! Native emission of the maps built-in functions lowered in
//! analysis/maps.rs. A union of map layouts dispatches on its variant, and
//! entries are widened to the result's layout where it is wider.

use super::equality::map_key_call;
use super::{
    Mapping, Representation, actor_frames, case, empty_list, exception, expression, list_element,
    list_iteration, located_bif_error, map_keys, match_term_error, needs_clone, owned,
    reported_error,
};
use crate::analysis::{
    ExprKind, FunctionId, ListDomain, MapFieldAccess, MapPart, MapsOperation, MatchException, Type,
    TypedExpr,
};
use crate::shapes::Repr;
use crate::shapes::Shape;
use std::collections::BTreeMap;
use std::fmt::Write as _;

mod layout;
use layout::{contains, dispatch, layouts, wrapped};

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
            representation.rust_type(value.ty)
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
                let key = shapes.convert(&owned("_key", key.ty, representation), key.ty, element);
                let map = shapes.convert("_map.clone()", map.ty, element);
                format!("{key}, {map}")
            },
            representation,
        );
        format!("return Err({error})")
    };
    // A native program that handles no error still reports the place. In the
    // others located_bif_error adds it.
    let place = |error| {
        let origin = representation
            .actor_frames
            .get(&actor_frames::site(lookup))
            .copied();
        if !representation.locates_failures {
            reported_error(error, origin, &lookup.span, representation)
        } else {
            error
        }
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
        let absent = raise(place(missing_key(
            key.ty,
            map.ty,
            (borrowed, member),
            "_map",
            pair,
            true,
            representation,
        )));
        if let Some(access) = access {
            let candidate = case::field_lookup(
                access,
                &format!("({borrowed})"),
                key.ty,
                lookup.ty,
                representation,
            );
            format!("match {candidate} {{ Some(value) => value, None => {absent} }}")
        } else {
            absent
        }
    };
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(map.ty) {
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
    map_get: bool,
    representation: Representation<'_>,
) -> String {
    let payload = representation.exception_member(&pair)
        .ok()
        .map_or_else(|| "None".into(), |index| {
            let key = owned("_key", key, representation);
            format!("Some(Box::new(MatchExceptionTerm::V{index}(crate::ExnShared::new(({key}, ({original}).clone())))))")
        });
    let hint = if key.is_atom() {
        let keys = exception::atom_keys(borrowed, member, representation);
        format!("({keys}).map(|keys| (_key, keys))")
    } else {
        "None".into()
    };
    let key_text = case::value_text("&_key", key, representation);
    let map_text = case::term_text(&format!("&({original})"), map, representation);
    format!(
        "RuntimeError::MapLookup {{ key: {key_text}, map: {map_text}, map_is_valid: true, explicit: false, map_get: {map_get}, payload: {payload}, hint: {hint} }}"
    )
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
            representation.rust_type(operand.ty)
        )
        .unwrap();
        expression(operand, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
    let shapes = representation.shapes;
    match operation {
        MapsOperation::List(part) => {
            let Some(element) = shapes.list_element(expr.ty).flatten() else {
                let list = empty_list(expr.ty, representation);
                write!(rust, "let _ = _map; {list} }}").unwrap();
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
                            std::iter::once(("__struct__", format!("{module:?}"), Type::ATOM))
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
                                MapPart::Values => shapes.convert(&value, value_ty, item),
                                MapPart::Entries => {
                                    let Some(Shape::Tuple(fields)) = shapes.get(item) else {
                                        unreachable!("a map entry is a key and a value");
                                    };
                                    let value = shapes.convert(&value, value_ty, fields[1]);
                                    format!("crate::ExnShared::new(({key:?}, {value}))")
                                }
                            };
                            let entry = shapes.convert(&entry, item, element);
                            write!(rust, "_items.push({entry}); ").unwrap();
                        }
                        return;
                    }
                    let Some((key, value)) = layout.1 else {
                        return;
                    };
                    let (item, item_ty) = match part {
                        MapPart::Entries => (
                            format!(
                                "crate::ExnShared::new(({}, {}))",
                                owned("*_k", key, representation),
                                owned("*_v", value, representation)
                            ),
                            tuples[index].expect("each map layout with entries has an entry tuple"),
                        ),
                        MapPart::Keys => (owned("*_k", key, representation), key),
                        MapPart::Values => (owned("*_v", value, representation), value),
                    };
                    let item = shapes.convert(&item, item_ty, element);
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
                        Some((domain, _)) if shapes.map_key_layouts_overlap(key, domain) => {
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
                                "remove_key",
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
                        let value = shapes.convert(
                            &owned(&format!("_struct.{index}"), *ty, representation),
                            *ty,
                            storage,
                        );
                        write!(rust, "_fields.insert({name:?}, {value}); ").unwrap();
                    }
                }
                rust.push_str("crate::ExnShared::new(_fields)");
            };
            if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(source) {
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
            let missing = shapes.convert("\"error\"", Type::ATOM, expr.ty);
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
                    if !shapes.map_key_layouts_overlap(key, domain) {
                        write!(rust, "let _ = _layout; {missing}").unwrap();
                        return;
                    }
                    let Some(Shape::Tuple(fields)) = shapes.get(tuple) else {
                        unreachable!("take finds a tuple")
                    };
                    let taken = shapes.convert("_found", value, fields[0]);
                    let pair = format!("crate::ExnShared::new(({taken}, {}))", wrapped(layout));
                    let found = shapes.convert(&pair, tuple, expr.ty);
                    let lookup =
                        map_key_call("_layout", "get", "&_key", key, domain, representation);
                    let remove = map_key_call(
                        "crate::ExnShared::make_mut(&mut _layout)",
                        "remove_key",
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
            if shapes.same_repr(expr.ty, operands[0].ty)
                && second.iter().all(|layout| layout.1.is_none())
            {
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
                    let inserted_key =
                        shapes.convert(&owned("*_k", entry_key, representation), entry_key, key);
                    let inserted_value = shapes.convert(
                        &owned("*_v", entry_value, representation),
                        entry_value,
                        value,
                    );
                    write!(rust, "for (_k, _v) in _layout.unordered() {{ _entries.insert({inserted_key}, {inserted_value}); }}").unwrap();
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
                    let Some((key, value)) = layout.1 else {
                        write!(rust, "let _ = &_map1; {wrap}").unwrap();
                        return;
                    };
                    // Keep the borrow on the receiver. A union lookup may also
                    // return None for keys outside the first map's domain.
                    let present = contains("(&_map1)", &first, "_k", key, representation);
                    let create = map_keys::constructor(Some(key), None, representation);
                    let entry_key = owned("*_k", key, representation);
                    let entry_value = owned("*_v", value, representation);
                    write!(rust, "let mut _entries = {create}; for (_k, _v) in _layout.unordered() {{ if {present} {{ _entries.insert({entry_key}, {entry_value}); }} }} let _layout = crate::ExnShared::new(_entries); {wrap}").unwrap();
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
            let inserted_key = shapes.convert("_key", element, *key);
            let inserted_value = shapes.convert(
                &owned("_value", operands[1].ty, representation),
                operands[1].ty,
                *value,
            );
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
    let missing = shapes.convert("\"error\"", Type::ATOM, result);
    dispatch(
        rust,
        "&_map",
        &layouts(map, representation),
        |rust, _, layout| {
            if let Some((domain, value)) = layout.1
                && shapes.map_key_layouts_overlap(domain, key)
            {
                let search = map_key_call("_layout", "get", "&_key", key, domain, representation);
                let value =
                    shapes.convert(&owned("*_value", value, representation), value, fields[1]);
                let found = shapes.convert(
                    &format!("crate::ExnShared::new((\"ok\", {value}))"),
                    hit,
                    result,
                );
                write!(
                    rust,
                    "match {search} {{ Some(_value) => {found}, None => {missing} }}"
                )
                .unwrap();
            } else {
                rust.push_str(&missing);
            }
        },
    );
}
