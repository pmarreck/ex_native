use super::{Mapping, Representation, case, expression, signed_offset};
use crate::analysis::{ExprKind, FunctionId, ResourceMode, StreamOperation, Type, TypedExpr};
use crate::emit::owned;
use crate::shapes::Repr;
use crate::shapes::Shape;
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub(super) fn consume<'a>(
    expr: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let ExprKind::ResourceConsume {
        operation,
        mode,
        stream,
        bound,
        state,
        element,
        hit,
        callbacks,
    } = &expr.kind
    else {
        unreachable!("resource emitter requires a resource enumeration")
    };
    let [start, next, cleanup] = callbacks.as_ref();
    let shapes = representation.shapes;
    let state_type = representation.rust_type(*state);
    let next_type = representation.rust_type(next.ty);
    let next_suspends = next.suspends(representation.suspending);
    let cleanup_suspends = cleanup.suspends(representation.suspending);
    let (async_next, await_next) = if next_suspends {
        ("async ", ".await")
    } else {
        ("", "")
    };
    let (async_cleanup, await_cleanup) = if cleanup_suspends {
        ("async ", ".await")
    } else {
        ("", "")
    };
    rust.push_str("{ let _for_source = ");
    expression(stream, indices, rust, line, mappings, representation);
    rust.push_str("; let _number = ");
    expression(bound, indices, rust, line, mappings, representation);
    rust.push_str(signed_offset(representation.bigint));
    rust.push_str("let _limit = _offset.unwrap_or(usize::MAX); ");
    if *operation == StreamOperation::Take {
        rust.push_str("if _limit == 0 { List::from_array([]) } else { ");
    }
    rust.push_str("let _start = ");
    expression(start, indices, rust, line, mappings, representation);
    let initial = shapes.convert("_start", start.ty, *state);
    write!(rust, "; let mut _state: {state_type} = {initial}; let _advance = {async_next}|_for_item: {state_type}| -> Result<{next_type}, RuntimeError> {{ Ok(").unwrap();
    expression(next, indices, rust, line, mappings, representation);
    write!(
        rust,
        ") }}; let _cleanup = {async_cleanup}|_for_item: {state_type}| -> Result<(), RuntimeError> {{ let _ = "
    )
    .unwrap();
    expression(cleanup, indices, rust, line, mappings, representation);
    rust.push_str("; Ok(()) }; ");

    if let Some(element) = element {
        let item_type = representation.rust_type(*element);
        rust.push_str("let mut _items = std::collections::VecDeque::new(); ");
        if *operation == StreamOperation::Fetch {
            rust.push_str("let mut _remaining = _limit; ");
        }
        write!(rust, "let mut _accept = |item: {item_type}| {{ if _negative {{ if _items.len() == _limit {{ _items.pop_front(); }} _items.push_back(item); false }} else {{ ").unwrap();
        match operation {
            StreamOperation::Take => rust.push_str("_items.push_back(item); _items.len() == _limit"),
            StreamOperation::Fetch => rust.push_str("if _remaining == 0 { _items.push_back(item); true } else { _remaining -= 1; false }"),
        }
        rust.push_str(" } }; ");
    }

    write!(rust, "'resource: loop {{ let _batch = match _advance(_state.clone()){await_next} {{ Ok(batch) => batch, Err(error) => {{ _cleanup(_state){await_cleanup}?; return Err(error); }} }}; ").unwrap();
    if next.diverges() {
        rust.push_str("unreachable!(\"diverging resource callback returned\"); ");
    } else {
        emit_batch(
            rust,
            next.ty,
            *mode,
            *state,
            *element,
            await_cleanup,
            representation,
        );
    }
    write!(rust, "}} _cleanup(_state){await_cleanup}?; ").unwrap();
    match operation {
        StreamOperation::Take => {
            rust.push_str(if element.is_some() {
                "List::from_values(_items.into_iter()) } }"
            } else {
                "List::from_array([]) } }"
            });
        }
        StreamOperation::Fetch => {
            let missing = shapes.convert("\"error\"", Type::ATOM, expr.ty);
            if let Some(hit) = hit {
                let found = shapes.convert("crate::ExnShared::new((\"ok\", item))", *hit, expr.ty);
                write!(rust, "let _found = if _negative && _items.len() < _limit {{ None }} else {{ _items.pop_front() }}; match _found {{ Some(item) => {found}, None => {missing} }} }}").unwrap();
            } else {
                write!(rust, "{missing} }}").unwrap();
            }
        }
    }
}

fn emit_batch(
    rust: &mut String,
    ty: Type,
    mode: ResourceMode,
    state: Type,
    element: Option<Type>,
    await_cleanup: &str,
    representation: Representation<'_>,
) {
    let shapes = representation.shapes;
    match shapes.get(ty) {
        Some(Shape::Union(members)) => {
            let Repr::Shape(id) = shapes.repr(ty) else {
                unreachable!()
            };
            rust.push_str("match _batch { ");
            for (index, member) in members.iter().enumerate() {
                write!(rust, "Shape{id}::V{index}(_batch) => {{ ").unwrap();
                emit_batch(
                    rust,
                    *member,
                    mode,
                    state,
                    element,
                    await_cleanup,
                    representation,
                );
                rust.push_str("}, ");
            }
            rust.push_str("} ");
        }
        Some(Shape::Tuple(fields)) if fields.len() == 2 => {
            let next_state = shapes.convert(
                &owned("_batch.1", fields[1], representation),
                fields[1],
                state,
            );
            write!(rust, "_state = {next_state}; ").unwrap();
            match mode {
                ResourceMode::Resource => {
                    rust.push_str("let _entries = &_batch.0; ");
                    emit_entries(rust, fields[0], element, await_cleanup, representation);
                }
                ResourceMode::Unfold => {
                    let element = element.expect("the unfold step yields a value");
                    let item = shapes.convert(
                        &owned("_batch.0", fields[0], representation),
                        fields[0],
                        element,
                    );
                    write!(rust, "if _accept({item}) {{ break 'resource; }} ").unwrap();
                }
            }
        }
        _ if mode == ResourceMode::Unfold => {
            if ty.is_atom() {
                rust.push_str("if _batch == \"nil\" { break 'resource; } ");
            }
            let value = case::value_text("&_batch", ty, representation);
            write!(rust, "return Err(RuntimeError::CaseClause({value})); ").unwrap();
        }
        _ => unreachable!("resource next callback returns a pair"),
    }
}

fn emit_entries(
    rust: &mut String,
    ty: Type,
    element: Option<Type>,
    await_cleanup: &str,
    representation: Representation<'_>,
) {
    let shapes = representation.shapes;
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(ty) {
        rust.push_str("match _entries { ");
        for (index, member) in members.iter().enumerate() {
            write!(rust, "Shape{id}::V{index}(_entries) => {{ ").unwrap();
            emit_entries(rust, *member, element, await_cleanup, representation);
            rust.push_str("}, ");
        }
        rust.push_str("} ");
    } else if ty.is_atom() {
        write!(rust, "if *_entries == \"halt\" {{ break 'resource; }} _cleanup(_state){await_cleanup}?; return Err(RuntimeError::EnumerableAtom(*_entries)); ").unwrap();
    } else if let Some(Some(item)) = shapes.list_element(ty) {
        let item = shapes.convert("entry", item, element.expect("resource item layout"));
        write!(
            rust,
            "for entry in _entries.iter().cloned() {{ if _accept({item}) {{ break 'resource; }} }} "
        )
        .unwrap();
    }
}
