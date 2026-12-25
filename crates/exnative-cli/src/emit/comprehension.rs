use super::{Mapping, Representation, expression, finish_bit_writer, project, signed_offset};
use crate::analysis::{
    ExprKind, ForCollection, FunctionId, Projection, StreamOperation, Type, TypedExpr,
};
use crate::emit::owned;
use crate::shapes::Shape;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub(super) fn consume_stream<'a>(
    expr: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let ExprKind::StreamConsume {
        operation,
        stream,
        bound,
        state,
        next,
    } = &expr.kind
    else {
        unreachable!("stream emitter requires an enumeration");
    };
    let shapes = representation.shapes;
    let Some(Shape::StreamIterate { initial, .. }) = shapes.get(stream.ty) else {
        unreachable!("stream enumeration retains the source layout");
    };
    let state_type = representation.rust_type(*state);
    let initial = shapes.convert(
        &owned("_for_source.0", *initial, representation),
        *initial,
        *state,
    );
    rust.push_str("{ let _for_source = ");
    expression(stream, indices, rust, line, mappings, representation);
    rust.push_str("; let _number = ");
    expression(bound, indices, rust, line, mappings, representation);
    rust.push_str(signed_offset(representation.bigint));
    write!(rust, "let mut _stream_state: {state_type} = {initial}; let _advance = |_for_item: {state_type}| -> Result<{state_type}, RuntimeError> {{ ").unwrap();
    if next.diverges() {
        expression(next, indices, rust, line, mappings, representation);
    } else {
        rust.push_str("let _next = ");
        expression(next, indices, rust, line, mappings, representation);
        let next = shapes.convert("_next", next.ty, *state);
        write!(rust, "; Ok({next})").unwrap();
    }
    rust.push_str(" }; if _negative { loop { _stream_state = _advance(_stream_state)?; } } let _limit = _offset.map_err(|_| RuntimeError::SystemLimit)?; ");
    match operation {
        StreamOperation::Take => {
            rust.push_str("let mut _items = Vec::new(); if _limit != 0 { _items.push(_stream_state.clone()); for _ in 1.._limit { _stream_state = _advance(_stream_state)?; _items.push(_stream_state.clone()); } } List::from_values(_items.into_iter()) }");
        }
        StreamOperation::Fetch => {
            rust.push_str("for _ in 0.._limit { _stream_state = _advance(_stream_state)?; } crate::ExnShared::new((\"ok\", _stream_state)) }");
        }
    }
}

pub(super) fn custom_collect<'a>(
    expr: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let ExprKind::ForCustomCollect {
        body,
        collector,
        unique,
    } = &expr.kind
    else {
        unreachable!("custom collector emitter requires a protocol call");
    };
    rust.push_str("{ let _for_setup = ");
    expression(
        &collector.into,
        indices,
        rust,
        line,
        mappings,
        representation,
    );
    let field = |index, ty| {
        project(
            collector.into.ty,
            &Projection::TupleElement(index),
            ty,
            representation,
        )
    };
    let initial = field(0, collector.initial);
    let callback = field(1, collector.callback);
    write!(rust, "; let _product = &_for_setup; let _for_initial = {initial}; let _for_callback = {callback}; ").unwrap();
    let accumulator = representation.shapes.convert(
        "_for_initial.clone()",
        collector.initial,
        collector.accumulator,
    );
    write!(rust, "let mut _for_accumulator = {accumulator}; ").unwrap();
    let asynchronous_push = collector
        .append
        .as_ref()
        .is_some_and(|(_, append)| append.suspends(representation.suspending));
    let asynchronous_progress = asynchronous_push || body.suspends(representation.suspending);
    rust.push_str(if asynchronous_progress {
        "let _for_progress = (async { "
    } else {
        "let _for_progress = (|| -> Result<(), RuntimeError> { "
    });
    if let Some((element, append)) = &collector.append {
        let asynchronous = if asynchronous_push { "async " } else { "" };
        write!(
            rust,
            "let mut _for_push = {asynchronous}|_for_yielded_item: {}| -> Result<(), RuntimeError> {{ ",
            representation.rust_type(*element)
        )
        .unwrap();
        rust.push_str("let _next = ");
        expression(append, indices, rust, line, mappings, representation);
        rust.push_str("; ");
        if !append.diverges() {
            let next = representation
                .shapes
                .convert("_next", append.ty, collector.accumulator);
            write!(rust, "_for_accumulator = {next}; ").unwrap();
        }
        rust.push_str("Ok(()) }; ");
        if *unique {
            rust.push_str("let mut _for_seen = std::collections::HashSet::new(); ");
        }
    }
    rust.push_str("let _ = ");
    expression(
        body,
        indices,
        rust,
        line,
        mappings,
        Representation {
            asynchronous_push,
            ..representation
        },
    );
    rust.push_str(if asynchronous_progress {
        "; Ok::<(), RuntimeError>(()) }).await; "
    } else {
        "; Ok(()) })(); "
    });
    rust.push_str("if let Err(_for_error) = _for_progress { let _ = ");
    expression(
        &collector.halt,
        indices,
        rust,
        line,
        mappings,
        representation,
    );
    rust.push_str("; return Err(_for_error); } ");
    expression(
        &collector.done,
        indices,
        rust,
        line,
        mappings,
        representation,
    );
    rust.push_str(" }");
}

pub(super) fn collect<'a>(
    expr: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let ExprKind::ForCollect {
        body,
        seed,
        element,
        collection,
        unique,
    } = &expr.kind
    else {
        unreachable!("collector emitter requires a collecting comprehension");
    };
    rust.push_str("{ ");
    if let Some(seed) = seed {
        rust.push_str("let _for_seed = ");
        expression(seed, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
    match collection {
        ForCollection::List => {
            let item = element
                .or_else(|| representation.shapes.list_element(expr.ty).flatten())
                .map(|ty| representation.rust_type(ty));
            rust.push_str(&list_collector_declaration(item));
        }
        ForCollection::Binary => rust.push_str(if seed.is_some() {
            "let mut _collected = _for_seed.as_bytes().to_vec(); "
        } else {
            "let mut _collected = Vec::new(); "
        }),
        ForCollection::Bits => rust.push_str(
            "let mut _collected = BitWriter::default(); _collected.append(_for_seed.bit_view())?; ",
        ),
        ForCollection::Map {
            key,
            value,
            seed_entries,
            ..
        } => {
            let storage = super::map_keys::storage_type(*key, representation);
            let create = super::map_keys::constructor(Some(*key), None, representation);
            write!(
                rust,
                "let mut _collected: {storage}<{}, {}> = {create}; ",
                representation.rust_type(*key),
                representation.rust_type(*value)
            )
            .unwrap();
            if let Some(seed) = seed {
                map_variants(
                    rust,
                    "_for_seed",
                    seed.ty,
                    seed_entries,
                    representation,
                    |rust, entry| {
                        if let Some((seed_key, seed_value)) = entry {
                            let key =
                                representation
                                    .shapes
                                    .convert("(*key).clone()", *seed_key, *key);
                            let value = representation.shapes.convert(
                                "(*value).clone()",
                                *seed_value,
                                *value,
                            );
                            write!(rust, "for (key, value) in _for_seed.iter() {{ _collected.insert({key}, {value}); }} ").unwrap();
                        }
                    },
                );
            }
        }
        ForCollection::Seed => {}
    }
    if let Some(element) = element {
        let item_type = *element;
        let element = representation.rust_type(*element);
        write!(
            rust,
            "let mut _for_push = |item: {element}| -> Result<(), RuntimeError> {{ "
        )
        .unwrap();
        match collection {
            ForCollection::List => rust.push_str("_collected.push(item); "),
            ForCollection::Binary => {
                rust.push_str("_collected.extend_from_slice(item.as_bytes()); ")
            }
            ForCollection::Bits => rust.push_str("_collected.append(item.bit_view())?; "),
            ForCollection::Map {
                key, value, items, ..
            } => {
                map_variants(
                    rust,
                    "item",
                    item_type,
                    items,
                    representation,
                    |rust, &(source_key, source_value)| {
                        let key = representation.shapes.convert(
                            &owned("item.0", source_key, representation),
                            source_key,
                            *key,
                        );
                        let value = representation.shapes.convert(
                            &owned("item.1", source_value, representation),
                            source_value,
                            *value,
                        );
                        write!(rust, "_collected.insert({key}, {value}); ").unwrap();
                    },
                );
            }
            ForCollection::Seed => unreachable!("a seed-only collector has no yielded elements"),
        }
        rust.push_str("Ok(()) }; ");
        if *unique {
            rust.push_str("let mut _for_seen = std::collections::HashSet::new(); ");
        }
    }
    rust.push_str("let _ = ");
    expression(
        body,
        indices,
        rust,
        line,
        mappings,
        Representation {
            asynchronous_push: false,
            ..representation
        },
    );
    if matches!(collection, ForCollection::Bits) {
        write!(
            rust,
            "; {} }}",
            finish_bit_writer("_collected", expr.ty, representation)
        )
        .unwrap();
        return;
    }
    rust.push_str(match collection {
        ForCollection::List => "; List::from_values(_collected.into_iter()) }",
        ForCollection::Binary => "; Binary::from_buffer(_collected) }",
        ForCollection::Map { .. } => "; crate::ExnShared::new(_collected) }",
        ForCollection::Seed => "; _for_seed }",
        ForCollection::Bits => unreachable!(),
    });
}

fn map_variants<T>(
    rust: &mut String,
    name: &str,
    ty: Type,
    variants: &[T],
    representation: Representation<'_>,
    emit: impl Fn(&mut String, &T),
) {
    if let (crate::shapes::Repr::Shape(id), Some(Shape::Union(_))) =
        representation.shapes.layout(ty)
    {
        write!(rust, "match {name} {{ ").unwrap();
        for (i, variant) in variants.iter().enumerate() {
            write!(rust, "Shape{id}::V{i}({name}) => {{ ").unwrap();
            emit(rust, variant);
            rust.push_str("}, ");
        }
        rust.push_str("} ");
    } else {
        emit(rust, &variants[0]);
    }
}

fn list_collector_declaration(element: Option<Cow<'_, str>>) -> String {
    let item = element.as_deref().unwrap_or("()");
    format!("let mut _collected: Vec<{item}> = Vec::new(); ")
}

#[cfg(test)]
mod tests {
    use super::list_collector_declaration;
    use std::borrow::Cow;

    #[test]
    fn empty_list_comprehension_annotates_unit_element_type() {
        assert_eq!(
            list_collector_declaration(None),
            "let mut _collected: Vec<()> = Vec::new(); "
        );
    }

    #[test]
    fn typed_list_comprehension_annotates_its_element_type() {
        assert_eq!(
            list_collector_declaration(Some(Cow::Borrowed("i64"))),
            "let mut _collected: Vec<i64> = Vec::new(); "
        );
    }
}
