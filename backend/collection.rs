// A normal call or stream pins the caller's entire arena prefix. While
// suspended, the caller cannot append to its containers. The callee can
// only construct fresh ones, so the prefix never points into the suffix.
// A tail call reuses the current scope, even across mutual recursion.
use super::{Arena, BYTE_LIMIT, TERM_LIMIT, Term};

// A large live graph near either cap can force a scan at every
// safepoint. Bound total scanning independently of application fuel.
// All frames and nested streams debit the same per-instance allowance.
pub(super) struct Work(pub(super) usize);

impl Work {
    fn charge(&mut self, count: usize) {
        self.0 = self
            .0
            .checked_sub(count)
            .unwrap_or_else(|| super::fail("garbage collection work limit exceeded"));
    }
}

pub(super) struct Scope {
    base: usize,
    prior_bytes: usize,
    interval: usize,
    next_terms: usize,
    next_bytes: usize,
}

impl Scope {
    pub(super) fn new(arena: &Arena) -> Self {
        let mut scope = Self {
            base: arena.terms.len(),
            prior_bytes: arena.bytes,
            interval: arena.interval,
            next_terms: 0,
            next_bytes: 0,
        };
        scope.schedule(scope.base, scope.prior_bytes);
        scope
    }

    // Allow more allocations as the surviving graph grows. Near either
    // limit, collect halfway to the cap instead of doubling past it.
    fn schedule(&mut self, count: usize, bytes: usize) {
        let next = |used: usize, base: usize, floor: usize, limit: usize| {
            used + (used - base).max(floor).min((limit - used) / 2)
        };
        self.next_terms = next(count, self.base, self.interval, TERM_LIMIT);
        self.next_bytes = next(bytes, self.prior_bytes, self.interval * 128, BYTE_LIMIT);
    }

    pub(super) fn due(&self, count: usize, bytes: usize, force: bool) -> bool {
        self.interval != 0 && (force || count >= self.next_terms || bytes >= self.next_bytes)
    }

    pub(super) fn keep(
        &mut self,
        terms: &mut Vec<Term>,
        bytes: &mut usize,
        work: &mut Work,
        mut result: i32,
    ) -> i32 {
        if self.due(terms.len(), *bytes, false) {
            self.collect(terms, bytes, work, std::slice::from_mut(&mut result));
        }
        result
    }

    // O(terms since scope entry + reachable edges + roots) work, no recursive traversal.
    pub(super) fn collect(
        &mut self,
        terms: &mut Vec<Term>,
        bytes: &mut usize,
        work: &mut Work,
        roots: &mut [i32],
    ) {
        work.charge(terms.len() - self.base + roots.len());
        // Mark iteratively. A tuple may share a child with a saved
        // element, and the child can be allocated after its container.
        let mut moved = vec![-1; terms.len() - self.base];
        let mut stack: Vec<_> = roots.to_vec();
        while let Some(handle) = stack.pop() {
            let index = handle as usize;
            if index < self.base || moved[index - self.base] != -1 {
                continue;
            }
            moved[index - self.base] = 0;
            if let Term::List(children) | Term::Tuple(children) = &terms[index] {
                work.charge(children.len());
                stack.extend_from_slice(children);
            }
        }

        // Slide survivors down, then fix references once every destination
        // is known. Truncation drops the old bignums and container storage.
        let mut end = self.base;
        *bytes = self.prior_bytes;
        for (offset, slot) in moved.iter_mut().enumerate() {
            if *slot == 0 {
                terms.swap(end, self.base + offset);
                *bytes += terms[end].bytes();
                *slot = end as i32;
                end += 1;
            }
        }
        terms.truncate(end);
        let relocate = |handle: i32| {
            if (handle as usize) < self.base {
                handle
            } else {
                moved[handle as usize - self.base]
            }
        };
        for term in &mut terms[self.base..] {
            if let Term::List(children) | Term::Tuple(children) = term {
                for child in children {
                    *child = relocate(*child);
                }
            }
        }
        for handle in roots {
            *handle = relocate(*handle);
        }
        self.schedule(end, *bytes);
    }
}
