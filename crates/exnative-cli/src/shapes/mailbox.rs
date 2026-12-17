//! Recursive fields of unfiltered receive tuples. If a worker sends
//! {Pid, {tag, Received}}, the next pass can see its own reply in the
//! program-wide mailbox. A union behind a shared tuple is a finite Rust
//! representation of that recursive field.
use super::{Shape, Shapes, Type, TypeKey};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Mailbox {
    fields: BTreeMap<(usize, usize), Projection>,
    slots: BTreeSet<usize>,
}

#[derive(Default)]
struct Projection {
    previous: Option<TypeKey>,
    observed: Option<TypeKey>,
    slot: Option<usize>,
}

impl Shapes {
    pub(crate) fn message_field(&mut self, arity: usize, field: usize, body: Type) -> Type {
        if !matches!(self.get(body), Some(Shape::Union(_))) {
            return body;
        }
        let projection = self.mailbox.fields.entry((arity, field)).or_default();
        // Unpinned, untagged root patterns of this arity all see the same
        // prior mailbox. No provisional messages are included here.
        let observed = body.canonical_key();
        debug_assert!(projection.observed.is_none_or(|key| key == observed));
        projection.observed = Some(observed);
        projection
            .slot
            .map_or(body, |slot| Type::Shape(super::ShapeId(slot)))
    }

    // Change slots only between passes. No consumer can make a decision
    // using a partially populated layout, or miss a change behind a stable id.
    pub(crate) fn finish_message_fields(&mut self) -> bool {
        let mut changed = false;
        for projection in self.mailbox.fields.values_mut() {
            let previous = projection.previous;
            let Some(key) = projection.observed.take() else {
                continue;
            };
            projection.previous = Some(key);
            if previous == Some(key) {
                continue;
            }
            let Type::Shape(body) = key.ty() else {
                unreachable!()
            };
            let layout = &self.shapes[body.0];
            let Shape::Union(members) = &layout.shape else {
                unreachable!()
            };
            if let Some(slot) = projection.slot {
                self.shapes[slot] = layout.clone();
                changed = true;
            } else if let Some(prior) = previous
                && members.iter().any(|member| {
                    let Type::Shape(id) = member else {
                        return false;
                    };
                    matches!(&self.shapes[id.0].shape, Shape::Tuple(fields)
                        if fields.iter().any(|field| field.canonical_key() == prior))
                })
            {
                // This node belongs to the projection. Never overwrite a
                // canonical interned union that other expressions may share.
                let slot = self.shapes.len();
                self.mailbox.slots.insert(slot);
                projection.slot = Some(slot);
                self.storage.reserve(slot);
                self.shapes.push(layout.clone());
                changed = true;
            }
        }
        changed
    }

    pub(super) fn is_mailbox_slot(&self, ty: Type) -> bool {
        matches!(ty, Type::Shape(id) if self.mailbox.slots.contains(&id.0))
    }

    pub(super) fn has_mailbox_slots(&self) -> bool {
        !self.mailbox.slots.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::{Shapes, Type};

    #[test]
    fn wrapped_message_field_converges_without_mutating_other_unions() {
        let mut shapes = Shapes::default();
        let initial = shapes.union([Type::Integer, Type::Binary]);
        let prior = shapes.message_field(2, 1, initial);
        assert!(!shapes.finish_message_fields());
        let wrapped = shapes.tuple(vec![Type::ATOM, prior]);
        let expanded = shapes.union([initial, wrapped]);
        shapes.message_field(2, 1, expanded);
        assert!(shapes.finish_message_fields());

        let slot = shapes.message_field(2, 1, expanded);
        assert!(shapes.is_mailbox_slot(slot));
        assert!(!shapes.same_repr(slot, expanded));
        let independent = shapes.message_field(3, 1, expanded);
        assert!(!shapes.is_mailbox_slot(independent));
        assert!(!shapes.finish_message_fields());
        let reply = shapes.tuple(vec![Type::ATOM, slot]);
        let body = shapes.union([initial, reply]);
        let result = shapes.message_field(2, 1, body);
        assert!(shapes.same_repr(result, slot));
        assert!(shapes.finish_message_fields());
        assert!(shapes.layout_contains(slot, reply));
        assert!(!shapes.layout_contains(independent, reply));
        shapes.message_field(2, 1, body);
        assert!(!shapes.finish_message_fields());
        assert!(shapes.is_sendable(slot));
        assert!(!shapes.has_exact_hash(slot));
        assert!(!shapes.is_ets_term(slot));
        assert!(!shapes.is_inspect_sort_key(slot));
        let handle = shapes.foreign_handle("local");
        let with_handle = shapes.union([body, handle]);
        shapes.message_field(2, 1, with_handle);
        assert!(shapes.finish_message_fields());
        assert!(!shapes.is_sendable(slot));
    }

    #[test]
    fn scalar_growth_does_not_create_a_recursive_name() {
        let mut shapes = Shapes::default();
        let first = shapes.union([Type::Integer, Type::ATOM]);
        shapes.message_field(2, 0, first);
        assert!(!shapes.finish_message_fields());
        let more = shapes.union([first, Type::Float]);
        shapes.message_field(2, 0, more);
        assert!(!shapes.finish_message_fields());
        assert!(!shapes.has_mailbox_slots());
    }
}
