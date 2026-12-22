//! Identity of the Rust storage for a type. The mapping is deliberately
//! exhaustive. Atom knowledge is semantic, never part of a Rust layout.
use super::{Shape, ShapeLayout, Shapes, Type};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Repr {
    Binary,
    Bitstring,
    BinaryList,
    Atom,
    Integer,
    Float,
    Shape(usize),
}

#[derive(Default)]
pub(super) struct Storage {
    ids: BTreeMap<StorageKey, usize>,
    layouts: Vec<usize>,
    witnesses: Vec<usize>,
    nominal: BTreeSet<usize>,
}

#[derive(Eq, Ord, PartialEq, PartialOrd)]
struct StorageKey {
    shape: Shape<Repr>,
    first_tuple_atom: Option<String>,
    tuple_tags: BTreeMap<Repr, BTreeSet<String>>,
    io_scan_callback: Option<(String, String)>,
    configured_fields: Option<super::ConfiguredFields>,
    iso_inspection: bool,
    distinct_float_keys: bool,
    no_struct_tag: bool,
    ipv6_socket: bool,
}

impl Storage {
    fn repr(&self, ty: Type) -> Repr {
        match ty {
            Type::Binary => Repr::Binary,
            Type::Bitstring => Repr::Bitstring,
            Type::BinaryList => Repr::BinaryList,
            Type::Atom(_) => Repr::Atom,
            Type::Integer => Repr::Integer,
            Type::Float => Repr::Float,
            Type::Shape(index) => Repr::Shape(self.layouts[index.0]),
        }
    }

    // Each recursive name is a nominal Rust type. It must not alias an
    // ordinary body, even when a later pass refines that body's layout.
    pub(super) fn reserve(&mut self, id: usize) {
        self.nominal.insert(id);
        assert_eq!(self.layouts.len(), id);
        self.layouts.push(self.witnesses.len());
        self.witnesses.push(id);
    }

    pub(super) fn is_nominal(&self, id: usize) -> bool {
        self.nominal.contains(&id)
    }

    pub(super) fn record(&mut self, id: usize, layout: &ShapeLayout) {
        let ShapeLayout {
            shape,
            first_tuple_atom,
            tuple_tags,
            start_targets: _,
            io_scan_callback,
            configured_fields,
            recursive_map,
            iso_inspection,
            distinct_float_keys,
            no_struct_tag,
            partial_fields: _,
            ipv6_socket,
        } = layout;
        if recursive_map.is_some() || matches!(shape, Shape::Union(items) if items.is_empty()) {
            self.reserve(id);
            return;
        }

        // Allocate storage names densely so extra semantic facts cannot
        // renumber later declarations.
        // Keep existing variant discriminators and inspection evidence
        // separate while projecting every nested type to storage.
        // A list of distinct atom values can carry useful positional facts
        // even when each position uses the same Rust element layout.
        let mut shape = shape.project(|ty| self.repr(ty));
        if let Shape::ListPrefix { element, facts } = &shape
            && facts.head.iter().all(|ty| ty == element)
            && (facts.rest == Some(*element) || (!facts.head.is_empty() && facts.rest.is_none()))
        {
            shape = Shape::List(Some(*element));
        }
        let key = StorageKey {
            shape,
            first_tuple_atom: first_tuple_atom.clone(),
            tuple_tags: tuple_tags
                .iter()
                .map(|(ty, names)| (self.repr(ty.ty()), names.clone()))
                .collect(),
            io_scan_callback: io_scan_callback.clone(),
            configured_fields: configured_fields.clone(),
            iso_inspection: *iso_inspection,
            distinct_float_keys: *distinct_float_keys,
            no_struct_tag: *no_struct_tag,
            ipv6_socket: *ipv6_socket,
        };
        let storage = *self.ids.entry(key).or_insert_with(|| {
            let next = self.witnesses.len();
            self.witnesses.push(id);
            next
        });
        assert_eq!(self.layouts.len(), id);
        self.layouts.push(storage);
    }

    pub(super) fn witnesses(&self) -> impl Iterator<Item = usize> + '_ {
        self.witnesses.iter().copied()
    }
}

impl Shapes {
    pub(crate) fn witness(&self, storage: usize) -> Type {
        Type::Shape(super::ShapeId(self.storage.witnesses[storage]))
    }

    pub(crate) fn layout(&self, ty: Type) -> (Repr, Option<&Shape>) {
        (self.repr(ty), self.get(ty))
    }

    pub(crate) fn repr(&self, ty: Type) -> Repr {
        self.storage.repr(ty)
    }

    pub(crate) fn same_repr(&self, left: Type, right: Type) -> bool {
        self.repr(left) == self.repr(right)
    }

    pub(crate) fn contains_repr(&self, layouts: &[Type], ty: Type) -> bool {
        layouts.iter().any(|&layout| self.same_repr(layout, ty))
    }
}

impl Repr {
    pub(crate) fn shape(self, shapes: &Shapes) -> Option<&Shape> {
        match self {
            Self::Shape(index) => shapes.get(Type::Shape(super::ShapeId(
                *shapes.storage.witnesses.get(index)?,
            ))),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Shapes, Type};
    use crate::analysis::FunctionId;

    #[test]
    fn semantic_variants_do_not_renumber_rust_declarations() {
        fn layouts(track: bool) -> Vec<super::Repr> {
            let mut shapes = Shapes::default();
            let mut seen = Vec::new();
            for name in ["first", "second", "third"] {
                let atom = if track { shapes.atom(name) } else { Type::ATOM };
                let pair = shapes.tuple(vec![Type::Integer, atom]);
                let list = shapes.list(Some(pair));
                let union = shapes.union([list, Type::Integer]);
                seen.extend([pair, list, union].map(|ty| shapes.repr(ty)));
            }
            let after = shapes.tuple(vec![Type::Binary, Type::Integer]);
            let stack = shapes.list(Some(after));
            let slot = shapes.reserve_recursive_source_stack(stack);
            seen.extend([after, stack, slot].map(|ty| shapes.repr(ty)));
            assert_eq!(shapes.iter().count(), 6);
            for (index, _) in shapes.iter() {
                assert_eq!(
                    shapes.repr(shapes.witness(index)),
                    super::Repr::Shape(index)
                );
            }
            seen
        }
        assert_eq!(layouts(true), layouts(false));
    }

    #[test]
    fn recursive_names_survive_body_changes() {
        let mut shapes = Shapes::default();
        let list = shapes.list(Some(Type::ATOM));
        let stack = shapes.reserve_recursive_source_stack(list);
        let exit = shapes.reserve_recursive_actor_exit(Type::ATOM);
        let map =
            shapes.reserve_recursive_map(FunctionId::new("Worker", "run", 1), vec![Type::ATOM], 0);
        let empty = shapes.map(None);
        let slots = [stack, exit, map];
        let names = slots.map(|ty| shapes.repr(ty));
        for (slot, body) in slots.into_iter().zip([list, Type::ATOM, empty]) {
            assert!(!shapes.same_repr(slot, body));
        }
        let pair = shapes.tuple(vec![exit, stack]);
        let next_list = shapes.list(Some(pair));
        let next_map = shapes.map(Some((Type::ATOM, map)));
        shapes.bind_recursive_source_stack(stack, next_list);
        shapes.bind_recursive_actor_exit(exit, pair);
        assert!(shapes.bind_recursive_map(map, next_map));
        assert_eq!(names, slots.map(|ty| shapes.repr(ty)));
        for (slot, body) in slots.into_iter().zip([next_list, pair, next_map]) {
            assert!(!shapes.same_repr(slot, body));
        }
    }

    #[test]
    fn message_variants_retain_their_dispatch_identity() {
        let mut shapes = Shapes::default();
        let first = shapes.tagged_tuple(vec![Type::ATOM, Type::Integer], "first");
        let second = shapes.tagged_tuple(vec![Type::ATOM, Type::Integer], "second");
        assert!(!shapes.same_repr(first, second));
        let scanner = |shapes: &mut Shapes, name: &str| {
            shapes.io_scan_request(vec![Type::ATOM; 5], "Scanner".into(), name.into())
        };
        let read = scanner(&mut shapes, "read");
        let parse = scanner(&mut shapes, "parse");
        assert!(!shapes.same_repr(read, parse));
    }
}
