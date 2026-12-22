//! A list made from a previous head preserves exactly one slot. A
//! recursive loop can keep copying that slot without introducing a
//! second origin. Unknown writes and conflicting origins must propagate
//! through the same edges as the concrete initial value.
use super::{BTreeMap, BTreeSet, ExprKind, Trace, TypedExpr};
use crate::analysis::ListAccess;
use std::collections::VecDeque;

impl Trace<'_, '_> {
    pub(super) fn copied_head(&self, items: &[TypedExpr]) -> Option<(usize, *const TypedExpr)> {
        let [item] = items else {
            return None;
        };
        let item = match item.kind {
            ExprKind::Variable(v) => *self.literals.get(&v)?,
            _ => item,
        };
        let ExprKind::ListAccess(ListAccess::Head, input) = &item.kind else {
            return None;
        };
        let getter = match &input.kind {
            ExprKind::Call(id, args) if args.is_empty() => &self.functions.get(id)?.body,
            _ => input.as_ref(),
        };
        let cell = super::super::calls::direct_getter(getter)?;
        if !matches!(&getter.kind,ExprKind::EnvRead{absent,..}
            if absent.as_deref().is_none_or(|v|matches!(v.kind,ExprKind::Raise(..))))
        {
            return None;
        }
        Some((cell, std::ptr::from_ref(input.as_ref())))
    }
}

#[derive(Default)]
pub(super) struct Copies {
    edges: BTreeMap<usize, BTreeSet<usize>>,
    roots: BTreeMap<usize, Option<usize>>,
    pending: VecDeque<usize>,
}

impl Copies {
    // A read changes at most twice: unvisited, one source, ambiguous.
    pub(super) fn observe(&mut self, read: usize, source: Option<usize>) {
        if let Some(old) = self.roots.get(&read) {
            if old.is_none() || *old == source {
                return;
            }
            self.roots.insert(read, None);
        } else {
            self.roots.insert(read, source);
        }
        self.pending.push_back(read);
    }

    pub(super) fn link(&mut self, earlier: usize, later: usize) {
        self.edges.entry(earlier).or_default().insert(later);
    }

    fn propagate(&mut self) {
        while let Some(id) = self.pending.pop_front() {
            let result = self.roots[&id];
            if let Some(next) = self.edges.remove(&id) {
                for &read in &next {
                    self.observe(read, result);
                }
                if result.is_some() {
                    self.edges.insert(id, next);
                }
            }
        }
    }

    pub(super) fn resolve(mut self) -> BTreeMap<usize, usize> {
        self.propagate();
        // A cycle with no input is not evidence. If it can join another
        // path, prevent that other path from hiding the missing input.
        let unseeded: Vec<_> = self
            .edges
            .keys()
            .filter(|id| !self.roots.contains_key(id))
            .copied()
            .collect();
        for id in unseeded {
            self.observe(id, None);
        }
        self.propagate();
        self.roots
            .into_iter()
            .filter_map(|(read, value)| Some((read, value?)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::Copies;

    #[test]
    fn recursive_copies_preserve_the_input_but_do_not_invent_one() {
        let mut graph = Copies::default();
        graph.observe(0, Some(40));
        for i in 0..4096 {
            graph.link(i, i + 1);
        }
        graph.link(4096, 2);
        graph.link(5000, 5001);
        graph.link(5001, 5000);
        graph.link(5000, 6000);
        graph.link(0, 6000);
        let sources = graph.resolve();
        assert_eq!(sources.len(), 4097);
        assert!((0..=4096).all(|id| sources.get(&id) == Some(&40)));
    }

    #[test]
    fn an_unknown_or_different_input_invalidates_a_previous_answer() {
        for other in [None, Some(17), Some(42)] {
            let mut graph = Copies::default();
            graph.observe(1, Some(17));
            graph.link(1, 2);
            graph.link(2, 3);
            graph.link(3, 2);
            graph.link(3, 4);
            graph.observe(9, other);
            graph.link(9, 8);
            graph.link(8, 7);
            graph.link(7, 2);
            let answer = graph.resolve();
            assert_eq!(answer.get(&1), Some(&17));
            for id in 2..=4 {
                assert_eq!(answer.get(&id).copied(), other.filter(|v| *v == 17));
            }
        }
    }
}
