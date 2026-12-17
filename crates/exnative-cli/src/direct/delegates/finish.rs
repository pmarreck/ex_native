//! The consumer may need a callback after a successful traversal, a
//! transformation of the protocol result, or cleanup even on failure.
//! Give every branch the same interface without moving effects across
//! acquisition, traversal or cleanup.
use super::{Controls, Outcome, Project, reads, variable};
use crate::wire::EnumerableCompletion as Completion;
use exnative_expander::meta::{atom, get, list, triple};
use exnative_syntax::term::Term;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Direct,
    Always,
    Success,
    Result,
    Transform,
    Mixed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Finish {
    kind: Kind,
    depth: usize,
}

impl Finish {
    pub(super) const DIRECT: Self = Self::new(Kind::Direct);
    const fn new(kind: Kind) -> Self {
        Self { kind, depth: 0 }
    }

    pub(super) fn combine(self, other: Self) -> Option<Self> {
        if other == Self::DIRECT || self == other {
            return Some(self);
        }
        if self == Self::DIRECT {
            return Some(other);
        }
        let simple = |mode: Self| {
            mode.depth == 0 && matches!(mode.kind, Kind::Always | Kind::Success | Kind::Mixed)
        };
        (simple(self) && simple(other)).then_some(Self::new(Kind::Mixed))
    }

    pub(super) fn completion(self) -> Option<Completion> {
        let mut mode = match self.kind {
            Kind::Direct => return None,
            Kind::Always => Completion::Always,
            Kind::Success => Completion::Success,
            Kind::Result => Completion::Result,
            Kind::Transform => Completion::Transform,
            Kind::Mixed => Completion::Mixed,
        };
        for _ in 0..self.depth {
            mode = Completion::Scoped(Box::new(mode))
        }
        Some(mode)
    }

    fn wrap(self, body: Term) -> Term {
        let (body, finish) = match self.kind {
            Kind::Transform => {
                let var = Term::call(
                    Term::atom("result"),
                    Term::keywords(vec![("version", Term::int(0))]),
                    Term::atom("nil"),
                );
                (body, callback(vec![var.clone()], var))
            }
            Kind::Result => {
                let wildcard = Term::call(Term::atom("_"), Term::list(vec![]), Term::atom("nil"));
                (body, callback(vec![wildcard], Term::atom("nil")))
            }
            Kind::Always => (callback(vec![], body), callback(vec![], Term::atom("nil"))),
            _ => (body, callback(vec![], Term::atom("nil"))),
        };
        let mut value = Term::tuple(vec![body, finish]);
        for _ in 0..self.depth {
            value = Term::tuple(vec![
                callback(vec![], value),
                callback(vec![], Term::atom("nil")),
            ]);
        }
        value
    }

    pub(super) fn adapt(self, body: Term, old: Self) -> Term {
        if self == old {
            return body;
        }
        if self.kind == Kind::Mixed {
            let (tag, value) = match old.kind {
                Kind::Direct => ("success", Self::new(Kind::Success).wrap(body)),
                Kind::Always => ("always", body),
                _ => ("success", body),
            };
            return Term::tuple(vec![Term::atom(tag), value]);
        }
        self.wrap(body)
    }
}

fn callback(params: Vec<Term>, body: Term) -> Term {
    let clause = Term::call(
        Term::atom("->"),
        Term::list(vec![]),
        Term::list(vec![Term::list(params), body]),
    );
    Term::call(
        Term::atom("fn"),
        Term::list(vec![]),
        Term::list(vec![clause]),
    )
}

fn block(meta: &Term, items: Vec<Term>) -> Term {
    Term::call(Term::atom("__block__"), meta.clone(), Term::list(items))
}

impl Project<'_> {
    pub(super) fn protected(
        &mut self,
        options: &Term,
        control: Controls,
    ) -> Option<(Term, Outcome)> {
        let mut body = get(options, "do")?;
        let mut cleanup = get(options, "after")?.clone();
        // Consecutive try/after scopes have already been entered before
        // acquisition. An outer cleanup still runs if the inner one raises.
        while let Some((head, meta, args)) = triple(body)
            && atom(head) == Some("try")
            && let Some([opts]) = list(args)
            && list(opts)?.len() == 2
            && let Some(inner) = get(opts, "after")
        {
            body = get(opts, "do")?;
            let finish = Term::keywords(vec![("do", inner.clone()), ("after", cleanup)]);
            cleanup = Term::call(head.clone(), meta.clone(), Term::list(vec![finish]));
        }
        if reads(&cleanup, &control) {
            return None;
        }
        let (source, mut outcome) = self.body(body, control)?;
        if outcome.finish == Finish::DIRECT {
            outcome.finish = Finish::new(Kind::Always);
        } else {
            outcome.finish.depth += 1;
        }
        let value = Term::tuple(vec![callback(vec![], source), callback(vec![], cleanup)]);
        Some((value, outcome))
    }

    pub(super) fn block(
        &mut self,
        items: &[Term],
        meta: &Term,
        control: Controls,
    ) -> Option<(Term, Outcome)> {
        let (last, prefix) = items.split_last()?;
        let mut parts = vec![];
        for (i, item) in prefix.iter().enumerate() {
            if !reads(item, &control) {
                parts.push(item.clone());
                continue;
            }
            let (assign, _, args) = triple(item)?;
            if atom(assign) != Some("=") {
                return None;
            }
            let [binding, value] = list(args)? else {
                return None;
            };
            let version = variable(binding)?;
            let effects = &prefix[i + 1..];
            if items[i + 1..].iter().any(|item| reads(item, &control)) {
                return None;
            }
            let (source, mut outcome) = self.body(value, control)?;
            if outcome.finish != Finish::DIRECT {
                return None;
            }
            let (kind, params, after) = if variable(last) == Some(version) && !effects.is_empty() {
                if effects.iter().any(|effect| reads(effect, &[version])) {
                    (Kind::Result, vec![binding.clone()], effects.to_vec())
                } else {
                    (Kind::Success, vec![], effects.to_vec())
                }
            } else {
                (
                    Kind::Transform,
                    vec![binding.clone()],
                    items[i + 1..].to_vec(),
                )
            };
            let callback = callback(params, block(meta, after));
            parts.push(Term::tuple(vec![source, callback]));
            outcome.finish = Finish::new(kind);
            return Some((block(meta, parts), outcome));
        }
        let (source, outcome) = self.body(last, control)?;
        parts.push(source);
        Some((block(meta, parts), outcome))
    }
}
