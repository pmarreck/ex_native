use super::{Shape, Shapes, Type, TypeKey};
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Use {
    Chardata,
    InspectSort,
}

enum Step {
    Enter(Type),
    Leave(TypeKey),
}

impl Shapes {
    // Elixir sorts whole entries with ordinary term ordering. These key
    // layouts agree with exact map order and no two distinct keys tie.
    pub fn is_inspect_sort_key(&self, ty: Type) -> bool {
        self.finite_sequence(ty, Use::InspectSort)
    }

    // This fast path emits a finite conversion for each nesting level.
    // Recursive layouts need the general Unicode conversion path.
    pub fn is_chardata(&self, ty: Type) -> bool {
        self.finite_sequence(ty, Use::Chardata)
    }

    // A shared child may occur in several branches of the same union.
    // A second visit after completion is safe. An edge back into the
    // current path would require infinitely many conversion steps.
    fn finite_sequence(&self, root: Type, usage: Use) -> bool {
        let sort = usage == Use::InspectSort;
        let mut pending = vec![Step::Enter(root)];
        let mut active = BTreeSet::new();
        let mut complete = BTreeSet::new();
        while let Some(step) = pending.pop() {
            let ty = match step {
                Step::Enter(ty) => ty,
                Step::Leave(key) => {
                    active.remove(&key);
                    complete.insert(key);
                    continue;
                }
            };
            let key = ty.canonical_key();
            if complete.contains(&key) {
                continue;
            }
            if !active.insert(key)
                || (sort && self.is_mailbox_slot(ty))
                || (!sort && self.is_cons_slot(ty))
            {
                return false;
            }
            pending.push(Step::Leave(key));
            match self.get(ty) {
                Some(Shape::Union(members)) => {
                    pending.extend(members.iter().copied().map(Step::Enter))
                }
                Some(Shape::List(None)) => {}
                Some(Shape::List(Some(element)) | Shape::ListPrefix { element, .. }) => {
                    pending.push(Step::Enter(*element));
                }
                Some(Shape::Tuple(fields)) if sort => {
                    pending.extend(fields.iter().copied().map(Step::Enter))
                }
                Some(Shape::RecursiveList(leaf)) if sort => pending.push(Step::Enter(*leaf)),
                Some(
                    Shape::ImproperCons { head, tail }
                    | Shape::ImproperList {
                        item: head,
                        terminal: tail,
                    },
                ) if sort => {
                    pending.extend([Step::Enter(*head), Step::Enter(*tail)]);
                }
                _ if matches!(ty, Type::Integer | Type::Binary | Type::BinaryList) => {}
                _ if sort && matches!(ty, Type::Atom(_) | Type::Bitstring) => {}
                _ => return false,
            }
        }
        true
    }
}

#[cfg(test)]
mod shared_layout_tests {
    use super::{Shapes, Type};
    use std::sync::atomic::Ordering;

    fn check_shared(predicate: fn(&Shapes, Type) -> bool) {
        for depth in [8, 16, 32] {
            for accepted in [true, false] {
                let mut shapes = Shapes::default();
                let mut value = if accepted { Type::Binary } else { Type::Float };
                for _ in 0..depth {
                    // Both alternatives reach the same previous layout.
                    let once = shapes.list(Some(value));
                    let twice = shapes.list(Some(once));
                    value = shapes.union([once, twice]);
                }
                shapes.lookups.store(0, Ordering::Relaxed);
                assert_eq!(predicate(&shapes, value), accepted);
                let count = shapes.lookups.load(Ordering::Relaxed);
                // Each level adds three types. Inspect each type for
                // eligibility and at most once more for its children.
                assert!(
                    (depth..=2 * (3 * depth + 1)).contains(&count),
                    "{count} lookups at depth {depth} (accepted={accepted})"
                );
            }
        }
    }

    #[test]
    fn chardata_checks_shared_layouts_once() {
        check_shared(Shapes::is_chardata);
    }

    #[test]
    fn inspect_sort_checks_shared_layouts_once() {
        check_shared(Shapes::is_inspect_sort_key);
    }
}
