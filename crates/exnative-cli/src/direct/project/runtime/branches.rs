//! Stage alternatives without evaluating their conditions at compile time.
//! Pattern bindings and assignments in a clause belong to that clause.
use super::{BTreeSet, Script, Term, atom, call, choices, get, list, triple};

pub(super) struct Clause<'a> {
    meta: &'a Term,
    head: &'a Term,
    pub body: &'a Term,
}

pub(super) fn clauses(options: &Term) -> Option<Vec<Clause<'_>>> {
    let arms = list(get(options, "do")?)?;
    if arms.is_empty() {
        return None;
    }
    arms.iter()
        .map(|arm| {
            let (op, meta, args) = triple(arm)?;
            let [head, body] = list(args)? else {
                return None;
            };
            if atom(op)? != "->" || list(head)?.len() != 1 {
                return None;
            }
            Some(Clause { meta, head, body })
        })
        .collect()
}

impl Clause<'_> {
    pub(super) fn scope(
        &self,
        locals: &choices::Locals,
        subject: Option<&Term>,
    ) -> choices::Locals {
        let mut scoped = locals.clone();
        if let Some(source) = subject {
            let [head] = list(self.head).expect("clause head") else {
                unreachable!()
            };
            choices::bind(&mut scoped, head, source);
        } else {
            choices::invalidate(&mut scoped, self.head);
        }
        scoped
    }

    fn with_body(self, body: Term) -> Term {
        Term::call(
            Term::atom("->"),
            self.meta.clone(),
            Term::list(vec![self.head.clone(), body]),
        )
    }
}

impl Script {
    // A selector known at build time still introduces a lexical scope.
    // Reuse the single-clause case lowering to return only the writes
    // from the selected body. Its local bindings stay inside the clause.
    pub(super) fn selected_branch(&mut self, meta: &Term, body: &Term) -> Result<(), String> {
        let wildcard = Term::call(Term::atom("_"), meta.clone(), Term::atom("nil"));
        let arm = Term::call(
            Term::atom("->"),
            meta.clone(),
            Term::list(vec![Term::list(vec![wildcard]), body.clone()]),
        );
        let options = Term::keywords(vec![("do", Term::list(vec![arm]))]);
        self.conditional("case", meta, &[Term::atom("ok")], &options)
    }

    /// All branches return the same tuple of staged writes. An empty
    /// list leaves a setting untouched, including its build-time default.
    pub(super) fn conditional(
        &mut self,
        op: &str,
        meta: &Term,
        prefix: &[Term],
        options: &Term,
    ) -> Result<(), String> {
        for subject in prefix {
            choices::invalidate(&mut self.locals, subject);
        }
        let branch = |locals, body: Option<&Term>| -> Result<Self, String> {
            let mut nested = Self {
                imported: self.imported,
                locals,
                next: self.next,
                ..Default::default()
            };
            if let Some(body) = body {
                nested.statement(body)?;
            }
            Ok(nested)
        };
        let arms = if matches!(op, "case" | "cond") {
            Some(clauses(options).ok_or("expected runtime configuration clauses")?)
        } else {
            None
        };
        let branches = if let Some(arms) = &arms {
            arms.iter()
                .map(|arm| branch(arm.scope(&self.locals, prefix.first()), Some(arm.body)))
                .collect::<Result<Vec<_>, _>>()?
        } else {
            let yes = get(options, "do").ok_or("runtime configuration needs a do branch")?;
            vec![
                branch(self.locals.clone(), Some(yes))?,
                branch(self.locals.clone(), get(options, "else"))?,
            ]
        };
        let mut keys = BTreeSet::new();
        for branch in &branches {
            self.next = self.next.max(branch.next);
            self.combines |= branch.combines;
            keys.extend(branch.values.keys().cloned());
        }
        let bindings = keys
            .iter()
            .map(|key| self.bind(key.clone(), meta))
            .collect();
        let (bodies, alternatives): (Vec<_>, Vec<_>) = branches
            .into_iter()
            .map(|mut branch| {
                let values = call(
                    "{}",
                    keys.iter()
                        .map(|key| {
                            branch
                                .values
                                .remove(key)
                                .unwrap_or_else(|| Term::list(vec![]))
                        })
                        .collect(),
                );
                branch.steps.push(values);
                (call("__block__", branch.steps), branch.boot)
            })
            .unzip();
        if let Some(writes) = alternatives.into_iter().reduce(choices::statements) {
            self.boot.extend(writes);
        }
        let rewritten = if let Some(arms) = arms {
            let clauses = arms
                .into_iter()
                .zip(bodies)
                .map(|(arm, body)| arm.with_body(body))
                .collect();
            Term::keywords(vec![("do", Term::list(clauses))])
        } else {
            Term::keywords(vec!["do", "else"].into_iter().zip(bodies).collect())
        };
        let mut args = prefix.to_vec();
        args.push(rewritten);
        let value = Term::call(Term::atom(op), meta.clone(), Term::list(args));
        self.steps.push(Term::call(
            Term::atom("="),
            meta.clone(),
            Term::list(vec![call("{}", bindings), value]),
        ));
        Ok(())
    }
}
