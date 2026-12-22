use super::{Shape, Shapes, Type};

impl Shapes {
    // A recursive traversal can return {tree, remainder}. The tree grows
    // by one level per inference pass even though the remainder is stable.
    // Tie the knot only for an unchanged base and a constructor whose only
    // growing children are exactly the previous projection. The next pass
    // still has to verify the complete inferred result against the body.
    pub(crate) fn recursive_tuple_candidate(&mut self, prior: Type, current: Type) -> Option<Type> {
        let [a, b] = self.tuple_pair(prior)?;
        let [c, d] = self.tuple_pair(current)?;
        let (base_ty, old_ty, new_ty) = if a.canonical_key() == c.canonical_key() {
            (a, b, d)
        } else if a.canonical_key() == d.canonical_key() {
            (a, b, c)
        } else if b.canonical_key() == c.canonical_key() {
            (b, a, d)
        } else if b.canonical_key() == d.canonical_key() {
            (b, a, c)
        } else {
            return None;
        };
        let Some(Shape::Tuple(base)) = self.get(base_ty) else {
            return None;
        };
        let Some(Shape::Tuple(old)) = self.get(old_ty) else {
            return None;
        };
        let Some(Shape::Tuple(new)) = self.get(new_ty) else {
            return None;
        };
        if base.len() != old.len() || old.len() != new.len() {
            return None;
        }
        let mut indices =
            (0..old.len()).filter(|&i| old[i].canonical_key() != new[i].canonical_key());
        let index = indices.next()?;
        if indices.next().is_some() {
            return None;
        }
        let leaf = base[index];
        // A scalar leaf and a tuple always have distinct storage. Never
        // reserve a recursive union if a join could collapse the cases.
        if matches!(leaf, Type::Shape(_)) {
            return None;
        }
        let (previous_node, next_node) = (old[index], new[index]);
        let projection = self.union([leaf, previous_node]);
        if !matches!(self.get(projection), Some(Shape::Union(_))) {
            return None;
        }
        let Some(Shape::Tuple(previous)) = self.get(previous_node) else {
            return None;
        };
        let Type::Shape(node) = next_node else {
            return None;
        };
        let mut layout = self.shapes[node.0].clone();
        let Shape::Tuple(fields) = &mut layout.shape else {
            return None;
        };
        if fields.len() != previous.len() {
            return None;
        }
        let mut children = vec![];
        for (i, (&before, &after)) in previous.iter().zip(fields.iter()).enumerate() {
            if before.canonical_key() == after.canonical_key() {
                continue;
            }
            if before.canonical_key() != leaf.canonical_key()
                || after.canonical_key() != projection.canonical_key()
            {
                return None;
            }
            children.push(i);
        }
        if children.is_empty() {
            return None;
        }
        let slot = self.bind_recursive_union(None, projection);
        for i in children {
            fields[i] = slot;
        }
        let node = self.intern_layout(layout);
        let body = self.union([leaf, node]);
        self.bind_recursive_union(Some(slot), body);
        let Type::Shape(parent) = new_ty else {
            unreachable!()
        };
        let mut branch_layout = self.shapes[parent.0].clone();
        let Shape::Tuple(recursive) = &mut branch_layout.shape else {
            unreachable!()
        };
        recursive[index] = node;
        let branch = self.intern_layout(branch_layout);
        let Type::Shape(wrapper) = current else {
            unreachable!()
        };
        let union = self.shapes[wrapper.0].clone().map_fields(|member| {
            if member.canonical_key() == new_ty.canonical_key() {
                branch
            } else {
                member
            }
        });
        let result = self.intern_layout(union);
        self.recursive_tuple_fields
            .insert(result.canonical_key(), (index, slot));
        Some(result)
    }

    fn tuple_pair(&self, ty: Type) -> Option<[Type; 2]> {
        if self.is_mailbox_slot(ty) || self.recursive_tuple_field(ty).is_some() {
            return None;
        }
        let Some(Shape::Union(types)) = self.get(ty) else {
            return None;
        };
        let &[left, right] = types.as_slice() else {
            return None;
        };
        Some([left, right])
    }

    pub(crate) fn recursive_tuple_field(&self, ty: Type) -> Option<(usize, Type)> {
        self.recursive_tuple_fields
            .get(&ty.canonical_key())
            .copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recursive_projection_keeps_its_tag_and_does_not_mutate_earlier_tuples() {
        let mut shapes = Shapes::default();
        let empty = shapes.atom("empty");
        let leaf = shapes.tagged_tuple(vec![empty, Type::Binary], "empty");
        let initial = shapes.tuple(vec![Type::Integer, empty, empty]);
        let first = shapes.tuple(vec![initial, Type::Binary]);
        let prior = shapes.union_with_tags([(leaf, Some("empty")), (first, None)]);
        let prefix = shapes.union([empty, initial]);
        let node = shapes.tuple(vec![Type::Integer, prefix, prefix]);
        let second = shapes.tuple(vec![node, Type::Binary]);
        let current = shapes.union_with_tags([(leaf, Some("empty")), (second, None)]);
        let result = shapes.recursive_tuple_candidate(prior, current).unwrap();
        let (index, slot) = shapes.recursive_tuple_field(result).unwrap();
        assert_eq!(index, 0);
        assert!(shapes.is_mailbox_slot(slot));
        assert!(shapes.tuple_pair(result).is_none());
        let other = shapes.recursive_tuple_candidate(prior, current).unwrap();
        let (_, independent) = shapes.recursive_tuple_field(other).unwrap();
        assert_ne!(slot.canonical_key(), independent.canonical_key());
        assert!(shapes.tuple_tags(result, leaf).unwrap().contains("empty"));
        assert!(shapes.recursive_tuple_field(current).is_none());
        let recursive = shapes.tuple(vec![Type::Integer, slot, slot]);
        let wrapper = shapes.tuple(vec![recursive, Type::Binary]);
        let inferred = shapes.union_with_tags([(leaf, Some("empty")), (wrapper, None)]);
        assert_eq!(result.canonical_key(), inferred.canonical_key());
        assert!(
            shapes
                .alternatives(&slot)
                .iter()
                .any(|member| member.canonical_key() == recursive.canonical_key())
        );
        let unchanged = shapes.tuple(vec![Type::Integer, prefix, prefix]);
        assert_eq!(unchanged.canonical_key(), node.canonical_key());
    }

    #[test]
    fn unrelated_atoms_and_changing_remainders_do_not_close_a_cycle() {
        let mut shapes = Shapes::default();
        let empty = shapes.atom("empty");
        let other = shapes.atom("other");
        let leaf = shapes.tuple(vec![Type::Binary, empty]);
        let initial = shapes.tuple(vec![Type::Integer, empty]);
        let first = shapes.tuple(vec![Type::Binary, initial]);
        let prior = shapes.union([leaf, first]);
        let prefix = shapes.union([empty, initial]);
        let unrelated = shapes.union([other, initial]);
        assert!(shapes.same_repr(prefix, unrelated));
        for (rest, child) in [(Type::Binary, unrelated), (Type::Float, prefix)] {
            let node = shapes.tuple(vec![Type::Integer, child]);
            let second = shapes.tuple(vec![rest, node]);
            let current = shapes.union([leaf, second]);
            assert!(shapes.recursive_tuple_candidate(prior, current).is_none());
        }
        assert!(!shapes.has_mailbox_slots());
    }
}
