//! Lazy iteration over one of several collection layouts.
use super::{CollectionArm, ListDomain, Repr, Representation, Shapes, Type, list_element};
use std::fmt::Write as _;

// Each chain adds a level to the generated Rust iterator type. Balance
// the expression so even large unions of stack arguments stay shallow.
// The order and early termination behavior are unchanged.
fn chain(rust: &mut String, items: &[String]) {
    match items {
        [] => unreachable!("an iterable union has at least one branch"),
        [one] => rust.push_str(one),
        _ => {
            let (left, right) = items.split_at(items.len() / 2);
            chain(rust, left);
            rust.push_str(".chain(");
            chain(rust, right);
            rust.push(')');
        }
    }
}

pub(super) fn list_iteration(
    rust: &mut String,
    source: Type,
    domain: &ListDomain,
    shapes: &Shapes,
) {
    match domain {
        ListDomain::Direct => rust.push_str("_source.iter().cloned()"),
        ListDomain::Union(element) => {
            let Repr::Shape(id) = shapes.repr(source) else {
                unreachable!("list union has a shape")
            };
            rust.push_str("{ ");
            // Only the selected variant has an iterator. Chaining the options
            // preserves each iterator's type and lets the consumer stop early.
            let mut candidates = Vec::new();
            for (index, variant) in shapes.alternatives(&source).iter().enumerate() {
                let Some(member) = list_element(*variant, shapes) else {
                    continue;
                };
                write!(rust, "let _list_{index} = if let Shape{id}::V{index}(list) = &_source {{ Some(list.iter()) }} else {{ None }}; ").unwrap();
                let mut iterator = format!("_list_{index}.into_iter().flatten().cloned()");
                if !shapes.same_repr(member, *element) {
                    let item = shapes.convert("item", member, *element);
                    write!(iterator, ".map(|item| {item})").unwrap();
                }
                candidates.push(iterator);
            }
            chain(rust, &candidates);
            rust.push_str(" }");
        }
    }
}

pub(super) fn range_iteration(
    source: &str,
    [first, last, step]: [usize; 3],
    bigint: bool,
) -> String {
    if bigint {
        format!("integer_range(&{source}.{first}, &{source}.{last}, &{source}.{step})")
    } else {
        format!(
            "for_range({source}.{first}, {source}.{last}, {source}.{step}, 0i64, |current, step| current.checked_add(*step))"
        )
    }
}

pub(super) fn mixed_iteration(
    rust: &mut String,
    source: Type,
    members: &[(usize, CollectionArm)],
    element: Type,
    representation: Representation<'_>,
) {
    let Repr::Shape(id) = representation.shapes.repr(source) else {
        unreachable!("mixed generator uses a union");
    };
    rust.push_str("{ ");
    let mut chains = Vec::with_capacity(members.len());
    for (index, arm) in members {
        let (iterator, item) = match arm {
            CollectionArm::List(item) => ("value.iter().cloned()".into(), *item),
            CollectionArm::Range(fields) => (
                range_iteration("value", *fields, representation.bigint),
                Type::Integer,
            ),
        };
        let value = representation.shapes.convert("item", item, element);
        write!(rust, "let _items_{index} = if let Shape{id}::V{index}(value) = &_source {{ Some({iterator}.map(|item| {value})) }} else {{ None }}; ").unwrap();
        chains.push(format!("_items_{index}.into_iter().flatten()"));
    }
    chain(rust, &chains);
    rust.push_str(" }");
}

#[test]
fn large_union_preserves_order_and_logarithmic_depth() {
    let items: Vec<_> = (0..257).map(|i| i.to_string()).collect();
    let mut rust = String::new();
    chain(&mut rust, &items);
    assert_eq!(
        rust.replace(')', "").split(".chain(").collect::<Vec<_>>(),
        items
    );
    let mut depth = 0;
    let mut peak = 0;
    for c in rust.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        peak = peak.max(depth);
    }
    assert_eq!(depth, 0);
    assert_eq!(peak, 9);
}
