// Each active enumeration owns its result. No allocation proportional
// to an unchecked bound. A negative take retains only the final suffix.
use super::{Arena, Term, collection::Scope, fail};
use std::collections::VecDeque;

pub(super) struct Take {
    pub(super) scope: Scope,
    limit: usize,
    suffix: bool,
    values: VecDeque<i32>,
}

impl Take {
    pub(super) fn new(n: i64, arena: &Arena) -> Self {
        Self {
            scope: Scope::new(arena),
            limit: usize::try_from(n.unsigned_abs()).unwrap_or(usize::MAX),
            suffix: n < 0,
            values: VecDeque::new(),
        }
    }

    pub(super) fn accept(&mut self, batch: &Term) -> bool {
        match batch {
            Term::Atom(name) if &**name == "halt" => false,
            Term::List(entries) => {
                for &item in entries {
                    if self.suffix && self.values.len() == self.limit {
                        self.values.pop_front();
                    }
                    if self.values.len() >= 200_000 {
                        fail("stream exceeded the list limit")
                    }
                    self.values.push_back(item);
                    if !self.suffix && self.values.len() == self.limit {
                        return false;
                    }
                }
                true
            }
            _ => fail("expected a list or :halt from Stream.resource"),
        }
    }

    // The final state survives through cleanup. After cleanup only the
    // retained output survives, even for a negative take or an early halt.
    pub(super) fn keep(
        &mut self,
        terms: &mut Vec<Term>,
        bytes: &mut usize,
        work: &mut super::collection::Work,
        state: i32,
        finished: bool,
    ) -> i32 {
        if !self.scope.due(terms.len(), *bytes, finished) {
            return state;
        }
        self.values.push_back(state);
        self.scope
            .collect(terms, bytes, work, self.values.make_contiguous());
        self.values.pop_back().unwrap()
    }

    pub(super) fn finish(self) -> Term {
        Term::List(self.values.into())
    }
}
