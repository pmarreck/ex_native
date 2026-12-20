//! Recursive server states and unfiltered mailbox projections.
//! If a worker sends
//! {Pid, {tag, Received}}, the next pass can see its own reply in the
//! program-wide mailbox. A union behind a shared tuple is a finite Rust
//! representation of that recursive field.
use super::{FunctionId, Shape, ShapeId, Shapes, Type, TypeKey};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Mailbox {
    servers: BTreeMap<FunctionId, (usize, TypeKey)>,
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
            .map_or(body, |slot| Type::Shape(ShapeId(slot)))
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

// Like a mailbox projection, a server state can recur behind a shared
// tuple. Each initializer needs a separate nominal union, even when the
// initial state and the first transition have identical storage.
impl Shapes {
    pub(crate) fn server_slot(&self, init: &FunctionId) -> Option<Type> {
        self.mailbox
            .servers
            .get(init)
            .map(|&(id, _)| Type::Shape(ShapeId(id)))
    }

    pub(crate) fn finish_server_states(
        &mut self,
        previous: &BTreeMap<FunctionId, Type>,
        observed: &mut BTreeMap<FunctionId, Type>,
    ) -> bool {
        let mut changed = false;
        for (init, body) in observed {
            let Type::Shape(index) = *body else { continue };
            if !matches!(self.get(*body), Some(Shape::Union(_))) {
                continue;
            }
            let key = body.canonical_key();
            let slot = if let Some(&(slot, prior)) = self.mailbox.servers.get(init) {
                if prior != key {
                    self.shapes[slot] = self.shapes[index.0].clone();
                    changed = true;
                }
                slot
            } else {
                let Some(&prior) = previous.get(init) else {
                    continue;
                };
                if key == prior.canonical_key() || !matches!(self.get(prior), Some(Shape::Union(_)))
                {
                    continue;
                }
                // Calls may widen the state parameter's atoms. Only its
                // original or widened value establishes recursion. Another
                // union with the same storage may hold unrelated atoms.
                let parameter = self.parameter(prior).canonical_key();
                if !self.alternatives(body).iter().any(|&member| {
                    matches!(self.get(member), Some(Shape::Tuple(fields))
                    if fields.iter().any(|field| {
                        let field = field.canonical_key();
                        field == prior.canonical_key() || field == parameter
                    }))
                }) {
                    continue;
                }
                let slot = self.shapes.len();
                self.mailbox.slots.insert(slot);
                self.storage.reserve(slot);
                self.shapes.push(self.shapes[index.0].clone());
                changed = true;
                slot
            };
            self.mailbox.servers.insert(init.clone(), (slot, key));
            *body = Type::Shape(ShapeId(slot));
        }
        changed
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

    #[test]
    fn a_different_atom_set_inside_a_tuple_is_not_recursive_state() {
        use crate::analysis::FunctionId;
        use std::collections::BTreeMap;

        let mut shapes = Shapes::default();
        let init = FunctionId::new("Worker", "init", 1);
        let empty = shapes.atom("empty");
        let key = shapes.atom("key");
        let state = shapes.union([empty, Type::Integer]);
        let data = shapes.union([key, Type::Integer]);
        assert!(shapes.same_repr(state, data));
        let pair = shapes.tuple(vec![Type::Integer, data]);
        let next = shapes.union([state, pair]);
        let previous = BTreeMap::from([(init.clone(), state)]);
        let mut observed = BTreeMap::from([(init.clone(), next)]);
        assert!(!shapes.finish_server_states(&previous, &mut observed));
        assert!(shapes.server_slot(&init).is_none());
    }

    #[test]
    fn deferred_calls_build_separate_state_unions_for_each_initializer() {
        use crate::analysis::FunctionId;
        use std::collections::BTreeMap;

        let mut shapes = Shapes::default();
        let a = FunctionId::new("First", "init", 1);
        let b = FunctionId::new("Second", "init", 1);
        let first = shapes.tuple(vec![Type::Integer, Type::ATOM]);
        let prior = shapes.union([Type::ATOM, first]);
        let previous = BTreeMap::from([(a.clone(), prior), (b.clone(), prior)]);
        let mut observed = previous.clone();
        assert!(!shapes.finish_server_states(&previous, &mut observed));
        let wrapped = shapes.tuple(vec![Type::Integer, prior]);
        let next = shapes.union([prior, wrapped]);
        observed.insert(a.clone(), next);
        observed.insert(b.clone(), next);
        assert!(shapes.finish_server_states(&previous, &mut observed));
        let left = shapes.server_slot(&a).unwrap();
        let right = shapes.server_slot(&b).unwrap();
        assert!(!shapes.same_repr(left, right));
        assert!(!shapes.same_repr(left, next));
        let nested = shapes.tuple(vec![Type::Integer, left]);
        let body = shapes.union([next, nested]);
        let mut changed = BTreeMap::from([(a.clone(), body)]);
        assert!(shapes.finish_server_states(&observed, &mut changed));
        assert!(shapes.layout_contains(left, nested));
        assert!(!shapes.layout_contains(right, nested));
        assert!(!shapes.layout_contains(next, nested));
        assert!(shapes.is_sendable(left));
        changed.insert(a.clone(), body);
        assert!(!shapes.finish_server_states(&observed, &mut changed));
        assert!(shapes.same_repr(changed[&a], left));
    }
}
