use super::{Mapping, Representation, coerce, expression, finish_bit_writer, type_name};
use crate::analysis::{ExprKind, ForCollection, FunctionId, Type, TypedExpr};
use std::collections::BTreeMap;
use std::fmt::Write as _;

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
        ForCollection::List => rust.push_str("let mut _collected = Vec::new(); "),
        ForCollection::Binary => {
            rust.push_str("let mut _collected = _for_seed.as_bytes().to_vec(); ")
        }
        ForCollection::Bits => rust.push_str(
            "let mut _collected = BitWriter::default(); _collected.append(_for_seed.bit_view())?; ",
        ),
        ForCollection::Map {
            key,
            value,
            seed_entry,
            ..
        } => {
            write!(rust, "let mut _collected: std::collections::HashMap<{}, {}> = std::collections::HashMap::new(); ",
                type_name(*key, representation), type_name(*value, representation)).unwrap();
            if let Some((seed_key, seed_value)) = seed_entry {
                let key = coerce("(*key).clone()", *seed_key, *key, representation.shapes);
                let value = coerce(
                    "(*value).clone()",
                    *seed_value,
                    *value,
                    representation.shapes,
                );
                write!(
                    rust,
                    "for (key, value) in _for_seed.iter() {{ _collected.insert({key}, {value}); }} "
                )
                .unwrap();
            }
        }
        ForCollection::Seed => {}
    }
    if let Some(element) = element {
        let element = type_name(*element, representation);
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
                key,
                value,
                item_entry,
                ..
            } => {
                map_item(rust, *key, *value, *item_entry, representation);
            }
            ForCollection::Seed => unreachable!("a seed-only collector has no yielded elements"),
        }
        rust.push_str("Ok(()) }; ");
        if *unique {
            rust.push_str("let mut _for_seen = std::collections::HashSet::new(); ");
        }
    }
    rust.push_str("let _ = ");
    expression(body, indices, rust, line, mappings, representation);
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
        ForCollection::Binary => "; Binary::Owned(_collected.into()) }",
        ForCollection::Map { .. } => "; std::rc::Rc::new(_collected) }",
        ForCollection::Seed => "; _for_seed }",
        ForCollection::Bits => unreachable!(),
    });
}

fn map_item(
    rust: &mut String,
    domain: Type,
    values: Type,
    (key, value): (Type, Type),
    representation: Representation<'_>,
) {
    let key = coerce("item.0.clone()", key, domain, representation.shapes);
    let value = coerce("item.1.clone()", value, values, representation.shapes);
    write!(rust, "_collected.insert({key}, {value}); ").unwrap();
}
