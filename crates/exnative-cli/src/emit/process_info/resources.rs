//! Typed values shared between single-field and snapshot queries.
use super::{EMPTY_LIST, ProcessInfoItem, Representation, Shape, Type};
use std::fmt::Write;

pub(super) fn variant(field: ProcessInfoItem) -> String {
    match field {
        ProcessInfoItem::GarbageCollection | ProcessInfoItem::Suspending => format!("{field:?}"),
        _ => format!("{field:?}(value)"),
    }
}

pub(super) fn render(field: ProcessInfoItem, tuple: Type, rep: Representation<'_>) -> String {
    match field {
        ProcessInfoItem::HeapSize
        | ProcessInfoItem::TotalHeapSize
        | ProcessInfoItem::StackSize
        | ProcessInfoItem::Reductions => {
            if rep.bigint {
                "Integer::Small(value as i64)".into()
            } else {
                "value as i64".into()
            }
        }
        ProcessInfoItem::ErrorHandler | ProcessInfoItem::Priority => "value".into(),
        ProcessInfoItem::Suspending => EMPTY_LIST.into(),
        ProcessInfoItem::GarbageCollection => collection(tuple, rep),
        _ => unreachable!("resource field"),
    }
}

// The native runtime uses reference counting. It has no generational
// collector, minimum heap reservation or configured maximum heap limit.
fn collection(tuple: Type, rep: Representation<'_>) -> String {
    let shapes = rep.shapes;
    let Some(Shape::Tuple(fields)) = shapes.get(tuple) else {
        unreachable!()
    };
    let pair = shapes
        .list_element(fields[1])
        .flatten()
        .expect("collection options");
    let Some(Shape::Tuple(fields)) = shapes.get(pair) else {
        unreachable!()
    };
    let value = fields[1];
    let limits = *shapes
        .alternatives(&value)
        .iter()
        .find(|&&ty| matches!(shapes.get(ty), Some(Shape::Map(..))))
        .expect("heap limits");
    let (_, option) = super::super::map_fields(limits, shapes).expect("limits entries");
    let create = super::super::map_keys::constructor(Some(Type::ATOM), Some("4"), rep);
    let zero = if rep.bigint {
        "Integer::Small(0)"
    } else {
        "0_i64"
    };
    let mut output = format!("{{ let mut _limits = {create}; ");
    for key in crate::shapes::HEAP_LIMIT_KEYS {
        let item = if key == "size" {
            shapes.convert(zero, Type::Integer, option)
        } else {
            shapes.convert("\"false\"", Type::ATOM, option)
        };
        write!(output, "_limits.insert({key:?}, {item}); ").unwrap();
    }
    let map = shapes.convert("crate::ExnShared::new(_limits)", limits, value);
    let n = shapes.convert(zero, Type::Integer, value);
    write!(
        output,
        "List::from_array([crate::ExnShared::new((\"max_heap_size\", {map})),"
    )
    .unwrap();
    for key in [
        "min_bin_vheap_size",
        "min_heap_size",
        "fullsweep_after",
        "minor_gcs",
    ] {
        write!(output, "crate::ExnShared::new(({key:?}, {n})),").unwrap();
    }
    output.push_str("]) }");
    output
}
