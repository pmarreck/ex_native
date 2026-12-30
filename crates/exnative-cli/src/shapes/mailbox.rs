//! Recursive server states and unfiltered mailbox projections.
//! If a worker sends
//! {Pid, {tag, Received}}, the next pass can see its own reply in the
//! program-wide mailbox. A union behind a shared tuple is a finite Rust
//! representation of that recursive field.
use super::{FunctionId, Shape, ShapeId, ShapeLayout, Shapes, Type, TypeKey};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Mailbox {
    root: Option<(Type, Type)>,
    seeds: BTreeMap<FunctionId, Type>,
    servers: BTreeMap<FunctionId, (usize, TypeKey)>,
    map_values: BTreeMap<Vec<TypeKey>, usize>,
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

    pub(super) fn is_server_storage(&self, ty: Type) -> bool {
        let Type::Shape(id) = ty else { return false };
        self.mailbox.servers.values().any(|&(slot, _)| slot == id.0)
            || self.mailbox.map_values.values().any(|&slot| slot == id.0)
    }

    #[cfg(test)]
    pub(super) fn has_mailbox_slots(&self) -> bool {
        !self.mailbox.slots.is_empty()
    }
}

// Like a mailbox projection, a server state can recur inside a
// shared container. Each initializer needs a separate nominal union, even when the
// initial state and the first transition have identical storage.
impl Shapes {
    // Reuse the recursion guards and nominal storage used by mailbox
    // unions. The caller owns the slot identity and decides when it can
    // be updated. Ordinary interned shapes remain immutable.
    pub(crate) fn bind_recursive_union(&mut self, slot: Option<Type>, body: Type) -> Type {
        let Type::Shape(layout) = body else {
            unreachable!("catch union")
        };
        debug_assert!(matches!(self.get(body), Some(Shape::Union(_))));
        if let Some(Type::Shape(index)) = slot {
            debug_assert!(self.mailbox.slots.contains(&index.0));
            self.shapes[index.0] = self.shapes[layout.0].clone();
            return Type::Shape(index);
        }
        let index = self.shapes.len();
        self.storage.reserve(index);
        self.mailbox.slots.insert(index);
        self.shapes.push(self.shapes[layout.0].clone());
        Type::Shape(ShapeId(index))
    }

    // A module can be started with distinct arguments in the same pass.
    // Keep every initial state, independently of earlier callback results.
    pub(crate) fn observe_server_seed(&mut self, init: &FunctionId, initial: Type) {
        if self.mailbox.servers.contains_key(init) {
            return;
        }
        let seed = match self.mailbox.seeds.get(init).copied() {
            Some(previous) => self.union([initial, previous]),
            None => initial,
        };
        self.mailbox.seeds.insert(init.clone(), seed);
    }

    pub(crate) fn server_slot(&self, init: &FunctionId) -> Option<Type> {
        self.mailbox
            .servers
            .get(init)
            .map(|&(id, _)| Type::Shape(ShapeId(id)))
    }

    // Nominal slots have to remain unions while the state grows. At the
    // first recursive pass a stack and its map values can both be atoms.
    fn server_layout(&mut self, state: Type) -> ShapeLayout {
        let body = if matches!(self.get(state), Some(Shape::Union(_))) {
            state
        } else {
            self.intern(Shape::Union(vec![state]))
        };
        let Type::Shape(id) = body else {
            unreachable!("interned union")
        };
        self.shapes[id.0].clone()
    }

    // A map stores all values in one union. If a field contains the
    // entire recursive state, flattening that union afresh on each pass
    // would put another copy of this map in its own storage layout.
    pub(crate) fn map_value_union(&mut self, values: impl Iterator<Item = Type>) -> Type {
        if self.mailbox.servers.is_empty() {
            return self.union(values);
        }
        let mut keys: Vec<_> = values.map(Type::canonical_key).collect();
        if !self
            .mailbox
            .servers
            .values()
            .any(|&(slot, _)| keys.contains(&TypeKey::Shape(ShapeId(slot))))
        {
            return self.union(keys.into_iter().map(TypeKey::ty));
        }
        keys.sort_unstable();
        keys.dedup();
        if keys.len() == 1 {
            return keys[0].ty();
        }
        if let Some(&slot) = self.mailbox.map_values.get(&keys) {
            return Type::Shape(ShapeId(slot));
        }
        let body = self.union(keys.iter().copied().map(TypeKey::ty));
        let layout = self.server_layout(body);
        let slot = self.shapes.len();
        self.storage.reserve(slot);
        self.mailbox.slots.insert(slot);
        self.shapes.push(layout);
        self.mailbox.map_values.insert(keys, slot);
        Type::Shape(ShapeId(slot))
    }

    pub(crate) fn finish_server_states(
        &mut self,
        previous: &BTreeMap<FunctionId, Type>,
        observed: &mut BTreeMap<FunctionId, Type>,
    ) -> bool {
        let mut changed = false;
        let seeds = std::mem::take(&mut self.mailbox.seeds);
        for (init, body) in observed {
            let Type::Shape(index) = *body else { continue };
            if !matches!(self.get(*body), Some(Shape::Union(_))) {
                continue;
            }
            let mut key = body.canonical_key();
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
                let matches_prior = |field: Type| {
                    let key = field.canonical_key();
                    key == prior.canonical_key() || key == parameter
                };
                if !self.alternatives(body).iter().any(|&member| {
                    self.layout_reaches(member, |field| {
                        matches_prior(field) ||
                            matches!(self.get(field), Some(Shape::Map(_, Some(fields))) if fields.values().copied().any(matches_prior))
                    })
                }) {
                    continue;
                }
                // Replay transitions from init with the recursive name in
                // scope. Keeping the unrolled prefix here would make pop
                // return all the provisional stack layouts on every pass.
                let seed = seeds.get(init).copied().unwrap_or(*body);
                key = seed.canonical_key();
                let layout = self.server_layout(seed);
                let slot = self.shapes.len();
                self.mailbox.slots.insert(slot);
                self.storage.reserve(slot);
                self.shapes.push(layout);
                changed = true;
                slot
            };
            self.mailbox.servers.insert(init.clone(), (slot, key));
            *body = Type::Shape(ShapeId(slot));
        }
        if changed {
            // Rebuild the dependent storage only at the pass boundary,
            // after all server state bodies have been updated.
            for (keys, slot) in self.mailbox.map_values.clone() {
                let body = self.union(keys.into_iter().map(TypeKey::ty));
                self.shapes[slot] = self.server_layout(body);
            }
        }
        changed
    }
}

impl Shapes {
    pub(crate) fn mailbox_body(&self, ty: Type) -> Option<Type> {
        self.mailbox
            .root
            .and_then(|(slot, body)| (ty.canonical_key() == slot.canonical_key()).then_some(body))
    }

    // A task can return an unfiltered message, or a list of them, in its
    // reply. When the new union contains the prior mailbox under a shared
    // container, give the whole mailbox a stable identity between passes.
    // Keep the body separate so a change behind that identity is visible.
    pub(crate) fn refine_mailbox(
        &mut self,
        previous: Option<Type>,
        observed: Option<Type>,
    ) -> Option<Type> {
        let Some(body) = observed.filter(|ty| matches!(self.get(*ty), Some(Shape::Union(_))))
        else {
            self.mailbox.root = None;
            return observed;
        };
        if self
            .mailbox
            .root
            .is_some_and(|(slot, _)| self.layout_contains(body, slot))
            || previous.is_some_and(|prior| {
                matches!(self.get(prior), Some(Shape::Union(_)))
                    && prior.canonical_key() != body.canonical_key()
                    && self.layout_contains(body, prior)
            })
        {
            let slot = self.bind_recursive_union(self.mailbox.root.map(|(slot, _)| slot), body);
            self.mailbox.root = Some((slot, body));
            return Some(slot);
        }
        // Retire this name when a new pass no longer embeds it. Existing
        // layouts can still refer to the old, now immutable slot.
        self.mailbox.root = None;
        observed
    }
}

#[cfg(test)]
mod tests {
    use super::{Shapes, Type};
    #[test]
    fn resetting_or_narrowing_the_mailbox_retires_its_old_name() {
        let mut shapes = Shapes::default();
        let prior = shapes.union([Type::Integer, Type::Binary]);
        let other = shapes.union([Type::Binary, Type::Float]);
        for next in [None, Some(other), Some(Type::Integer)] {
            let list = shapes.list(Some(prior));
            let wrapped = shapes.list(Some(list));
            let first = shapes.union([prior, wrapped]);
            let slot = shapes.refine_mailbox(Some(prior), Some(first)).unwrap();
            let list = shapes.list(Some(slot));
            let nested = shapes.list(Some(list));
            let repeated = shapes.union([prior, nested]);
            let result = shapes.refine_mailbox(Some(slot), Some(repeated)).unwrap();
            assert_eq!(slot.canonical_key(), result.canonical_key());
            assert_eq!(
                shapes
                    .refine_mailbox(Some(slot), next)
                    .map(Type::canonical_key),
                next.map(Type::canonical_key)
            );
            assert!(shapes.mailbox_body(slot).is_none());
            let joined = shapes.union([slot, Type::Integer]);
            assert_ne!(joined.canonical_key(), slot.canonical_key());
            assert_eq!(shapes.alternatives(&slot).len(), 3);
        }
    }

    #[test]
    fn whole_message_lists_keep_the_recursive_slot_until_a_new_variant_arrives() {
        let mut shapes = Shapes::default();
        let initial = shapes.union([Type::Integer, Type::Binary]);
        let list = shapes.list(Some(initial));
        let reply = shapes.tuple(vec![Type::ATOM, list]);
        let expanded = shapes.union([initial, reply]);
        assert!(shapes.refine_mailbox(None, Some(initial)).is_some());
        assert!(shapes.mailbox_body(initial).is_none());
        let slot = shapes
            .refine_mailbox(Some(initial), Some(expanded))
            .unwrap();
        assert!(shapes.is_mailbox_slot(slot));
        let nested = shapes.list(Some(slot));
        let reply = shapes.tuple(vec![Type::ATOM, nested]);
        let body = shapes.union([initial, reply]);
        let current = shapes.refine_mailbox(Some(slot), Some(body)).unwrap();
        assert_eq!(current.canonical_key(), slot.canonical_key());
        assert_eq!(
            shapes.mailbox_body(slot).unwrap().canonical_key(),
            body.canonical_key()
        );
        let joined = shapes.union([slot, Type::Integer]);
        assert_eq!(joined.canonical_key(), slot.canonical_key());
        let more = shapes.union([slot, Type::Float]);
        assert_ne!(more.canonical_key(), slot.canonical_key());
        assert_eq!(shapes.alternatives(&initial).len(), 2);
        assert_eq!(shapes.alternatives(&slot).len(), 3);
        assert_eq!(shapes.alternatives(&more).len(), 4);
    }

    #[test]
    fn sendability_walks_shared_layouts_once_before_mailbox_inference() {
        use std::sync::atomic::Ordering;

        for depth in [8, 16, 32, 48] {
            for sendable in [true, false] {
                let mut shapes = Shapes::default();
                let mut value = if sendable {
                    Type::Integer
                } else {
                    shapes.foreign_handle("file")
                };
                // Each tuple refers twice to the same child. Expanding the
                // graph into a tree would inspect 2^depth leaves.
                for _ in 0..depth {
                    value = shapes.tuple(vec![value, value]);
                }
                assert!(!shapes.has_mailbox_slots());
                shapes.lookups.store(0, Ordering::Relaxed);
                assert_eq!(shapes.is_sendable(value), sendable);
                let lookups = shapes.lookups.load(Ordering::Relaxed);
                // One predicate and one child lookup per distinct type.
                assert!(
                    (depth..=2 * (depth + 1)).contains(&lookups),
                    "{lookups} lookups at depth {depth} (sendable={sendable})"
                );
            }
        }
    }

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
        assert!(shapes.is_map_key(left));
        assert!(shapes.is_ets_term(left));
        assert!(!shapes.is_portable_hash_term(left));

        // Revisiting a recursive field must not hide a later bad field.
        let handle = shapes.foreign_handle("local");
        let with_handle = shapes.tuple(vec![left, handle]);
        let body = shapes.union([left, with_handle]);
        changed.insert(a, body);
        assert!(shapes.finish_server_states(&observed, &mut changed));
        assert!(!shapes.is_map_key(left));
        assert!(!shapes.is_ets_term(left));
        assert!(shapes.is_ets_term(right));
    }

    #[test]
    fn recursive_transitions_replace_the_unrolled_prefix_and_update_atom_map_values() {
        use crate::analysis::FunctionId;
        use std::collections::BTreeMap;

        let mut shapes = Shapes::default();
        let init = FunctionId::new("Stack", "init", 1);
        let entry = shapes.tuple(vec![Type::Integer, Type::ATOM]);
        let prior = shapes.union([Type::ATOM, entry]);
        let wrapped = shapes.tuple(vec![Type::Integer, prior]);
        let unrolled = shapes.union([prior, wrapped]);
        let previous = BTreeMap::from([(init.clone(), prior)]);
        let mut observed = BTreeMap::from([(init.clone(), unrolled)]);
        shapes.observe_server_seed(&init, Type::ATOM);
        assert!(shapes.finish_server_states(&previous, &mut observed));
        let slot = observed[&init];
        assert_eq!(shapes.alternatives(&slot).len(), 1);
        let values = shapes.map_value_union([Type::ATOM, slot].into_iter());
        let nested = shapes.tuple(vec![Type::Integer, slot]);
        let body = shapes.union([slot, nested]);
        let mut next = BTreeMap::from([(init.clone(), body)]);
        assert!(shapes.finish_server_states(&observed, &mut next));
        for ty in [slot, values] {
            assert_eq!(shapes.alternatives(&ty).len(), 2);
            assert!(shapes.layout_contains(ty, nested));
            assert!(!shapes.layout_contains(ty, entry));
            assert!(!shapes.layout_contains(ty, wrapped));
        }
        next.insert(init, body);
        assert!(!shapes.finish_server_states(&observed, &mut next));
    }

    #[test]
    fn recursive_map_storage_tracks_state_changes_without_replacing_ordinary_unions() {
        use crate::analysis::FunctionId;
        use std::collections::BTreeMap;

        let mut shapes = Shapes::default();
        let init = FunctionId::new("Stack", "init", 1);
        let state = shapes.union([Type::ATOM, Type::Integer]);
        let previous = BTreeMap::from([(init.clone(), state)]);
        let values = shapes.union([Type::Float, state]);
        let fields = |rest| {
            Some(BTreeMap::from([
                ("top".into(), Type::Float),
                ("rest".into(), rest),
            ]))
        };
        let entry = shapes.map_literal(Some((Type::ATOM, values)), fields(state), false);
        let body = shapes.union([state, entry]);
        let mut observed = BTreeMap::from([(init.clone(), body)]);
        assert!(shapes.finish_server_states(&previous, &mut observed));
        let slot = shapes.server_slot(&init).unwrap();
        let ordinary = shapes.union([Type::Float, slot]);
        let storage = shapes.map_value_union([Type::Float, slot].into_iter());
        assert!(!shapes.same_repr(ordinary, storage));
        let nested = shapes.map_literal(Some((Type::ATOM, storage)), fields(slot), false);
        let updated = shapes.union([body, nested]);
        let mut next = BTreeMap::from([(init.clone(), updated)]);
        assert!(shapes.finish_server_states(&observed, &mut next));
        assert!(shapes.layout_contains(storage, nested));
        assert!(!shapes.layout_contains(ordinary, nested));
        let reused = shapes.map_value_union([slot, Type::Float].into_iter());
        assert!(shapes.same_repr(reused, storage));
        assert!(shapes.is_sendable(slot));
    }
}
