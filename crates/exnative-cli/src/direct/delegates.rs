//! A reducer which forwards both controls unchanged can be consumed as
//! a list or range. Prove that for every clause before building a separate
//! one-argument function. Keep the original reduce/3 for explicit calls.
use super::{Lowering, enumerable, function, patterns, tuple, variable};
use crate::wire::{EnumerableCompletion, EnumerableSource as Domain, Function};
use exnative_expander::{
    ExpandedModule,
    meta::{atom, get, list, triple},
};
use exnative_syntax::term::Term;
use std::collections::{BTreeMap, BTreeSet};

type Key = (String, String);
type Controls = [u32; 2];

fn reads(term: &Term, control: &[u32]) -> bool {
    if let Some(v) = variable(term) {
        return control.contains(&v);
    }
    match term {
        Term::Tuple(parts) => parts.iter().any(|part| reads(part, control)),
        Term::List { items, tail } => {
            items.iter().any(|item| reads(item, control))
                || tail.as_ref().is_some_and(|t| reads(t, control))
        }
        Term::Map(items) => items
            .iter()
            .any(|(k, v)| reads(k, control) || reads(v, control)),
        _ => false,
    }
}

#[derive(Clone, Copy)]
struct Outcome {
    domain: Domain,
    cleanup: bool,
}

impl Outcome {
    fn combine(self, other: Self) -> Option<Self> {
        if self.cleanup != other.cleanup {
            return None;
        }
        let domain = match (self.domain, other.domain) {
            (Domain::List, Domain::List) => Domain::List,
            (Domain::Range, Domain::Range) => Domain::Range,
            _ => Domain::ListOrRange,
        };
        Some(Self { domain, ..self })
    }
}

struct Target {
    companion: Option<String>,
    outcome: Outcome,
    public: bool,
}

struct Candidate<'a> {
    clauses: &'a [Term],
    public: bool,
    name: String,
}

struct Projection {
    clauses: Vec<Term>,
    callees: BTreeSet<Key>,
}

fn callback(body: Term) -> Term {
    let empty = Term::list(vec![]);
    let clause = Term::call(
        Term::atom("->"),
        empty.clone(),
        Term::list(vec![empty.clone(), body]),
    );
    Term::call(Term::atom("fn"), empty, Term::list(vec![clause]))
}

struct Project<'a> {
    targets: &'a BTreeMap<Key, Target>,
    owner: &'a str,
    callees: BTreeSet<Key>,
}

impl Project<'_> {
    fn clauses(&mut self, clauses: &[Term]) -> Option<(Vec<Term>, Outcome)> {
        let mut projected = Vec::new();
        let mut outcome: Option<Outcome> = None;
        for clause in clauses {
            let [meta, params, guards, body] = tuple(clause) else {
                return None;
            };
            let [source, state, callback] = list(params)? else {
                return None;
            };
            let control = [variable(state)?, variable(callback)?];
            if control[0] == control[1] || reads(source, &control) || reads(guards, &control) {
                return None;
            }
            let (body, mode) = self.body(body, control)?;
            outcome = Some(match outcome {
                Some(existing) => existing.combine(mode)?,
                None => mode,
            });
            projected.push(Term::tuple(vec![
                meta.clone(),
                Term::list(vec![source.clone()]),
                guards.clone(),
                body,
            ]));
        }
        Some((projected, outcome?))
    }

    fn body(&mut self, body: &Term, control: Controls) -> Option<(Term, Outcome)> {
        let (head, meta, args) = triple(body)?;
        let args = list(args)?;
        let call = |parts| Term::call(head.clone(), meta.clone(), Term::list(parts));
        match (atom(head), args) {
            (Some("__block__"), items) => {
                let (last, prefix) = items.split_last()?;
                if prefix.iter().any(|item| reads(item, &control)) {
                    return None;
                }
                let (source, mode) = self.body(last, control)?;
                let mut parts = prefix.to_vec();
                parts.push(source);
                Some((call(parts), mode))
            }
            (Some("try"), [options]) if list(options)?.len() == 2 => {
                let after = get(options, "after")?;
                if reads(after, &control) {
                    return None;
                }
                let (source, mode) = self.body(get(options, "do")?, control)?;
                if mode.cleanup {
                    return None;
                }
                Some((
                    Term::tuple(vec![callback(source), callback(after.clone())]),
                    Outcome {
                        cleanup: true,
                        ..mode
                    },
                ))
            }
            (Some("case" | "cond"), _) => {
                let (options, inputs) = args.split_last()?;
                if inputs.iter().any(|t| reads(t, &control)) || list(options)?.len() != 1 {
                    return None;
                }
                let mut outcome: Option<Outcome> = None;
                let mut arms = vec![];
                for clause in list(get(options, "do")?)? {
                    let (arrow, meta, args) = triple(clause)?;
                    let [pattern, body] = list(args)? else {
                        return None;
                    };
                    if atom(arrow) != Some("->") || reads(pattern, &control) {
                        return None;
                    }
                    let (body, mode) = self.body(body, control)?;
                    outcome = Some(match outcome {
                        Some(existing) => existing.combine(mode)?,
                        None => mode,
                    });
                    arms.push(Term::call(
                        arrow.clone(),
                        meta.clone(),
                        Term::list(vec![pattern.clone(), body]),
                    ));
                }
                let mut parts = inputs.to_vec();
                parts.push(Term::keywords(vec![("do", Term::list(arms))]));
                Some((call(parts), outcome?))
            }
            (_, [source, state, callback])
                if [variable(state)?, variable(callback)?] == control
                    && !reads(source, &control) =>
            {
                let (owner, name, remote) = if let Some(local) = atom(head) {
                    (self.owner, local, None)
                } else {
                    let (dot, position, path) = triple(head)?;
                    let [owner, name] = list(path)? else {
                        return None;
                    };
                    if atom(dot) != Some(".") {
                        return None;
                    }
                    (atom(owner)?, atom(name)?, Some((dot, position)))
                };
                let key = (owner.to_owned(), name.to_owned());
                let target = self.targets.get(&key)?;
                if remote.is_some() && !target.public {
                    return None;
                }
                let projected = if let Some(companion) = &target.companion {
                    self.callees.insert(key);
                    let function = Term::atom(companion);
                    let head = if let Some((dot, position)) = remote {
                        Term::call(
                            dot.clone(),
                            position.clone(),
                            Term::list(vec![Term::atom(owner), function]),
                        )
                    } else {
                        function
                    };
                    Term::call(head, meta.clone(), Term::list(vec![source.clone()]))
                } else {
                    // A quoted tuple of arity four is normally a {} call.
                    // Only this private intermediate form uses a raw tuple.
                    Term::tuple(vec![
                        Term::atom("enumerable_delegate"),
                        meta.clone(),
                        Term::atom(owner),
                        source.clone(),
                    ])
                };
                Some((projected, target.outcome))
            }
            _ => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Plan {
    projections: BTreeMap<Key, Projection>,
    targets: BTreeMap<Key, Target>,
}

impl Plan {
    pub(super) fn build(modules: &[ExpandedModule]) -> Self {
        let mut plan = Self::default();
        if !modules.iter().any(|m| enumerable::implementation(&m.name)) {
            return plan;
        }
        let mut candidates = BTreeMap::new();
        let mut roots = BTreeSet::new();
        for module in modules {
            let Some((_, Term::Map(info), _)) = module.payload.as_ref().ok().and_then(triple)
            else {
                continue;
            };
            let Some(defs) = info
                .iter()
                .find(|(k, _)| atom(k) == Some("definitions"))
                .and_then(|(_, v)| list(v))
            else {
                continue;
            };
            let mut used: BTreeSet<_> = defs
                .iter()
                .filter_map(|def| tuple(tuple(def).first()?).first().and_then(atom))
                .map(str::to_owned)
                .collect();
            for def in defs {
                let [signature, kind, _, clauses] = tuple(def) else {
                    continue;
                };
                let [Term::Atom(name), arity] = tuple(signature) else {
                    continue;
                };
                if super::number(arity) != Some(3) || !matches!(atom(kind), Some("def" | "defp")) {
                    continue;
                }
                let Some(clauses) = list(clauses) else {
                    continue;
                };
                let key = (module.name.clone(), name.clone());
                let public = atom(kind) == Some("def");
                if public && name == "reduce" && enumerable::implementation(&module.name) {
                    roots.insert(key.clone());
                }
                let name = enumerable::helper_name(&mut used, "enumerable_source");
                candidates.insert(
                    key,
                    Candidate {
                        clauses,
                        public,
                        name,
                    },
                );
            }
        }
        for (module, domain) in [
            ("Elixir.Enumerable.List", Domain::List),
            ("Elixir.Enumerable.Range", Domain::Range),
            ("Elixir.Enumerable", Domain::ListOrRange),
        ] {
            let key = (module.to_owned(), "reduce".to_owned());
            if !candidates.contains_key(&key)
                && (!matches!(domain, Domain::ListOrRange) || plan.targets.len() == 2)
            {
                plan.targets.insert(
                    key,
                    Target {
                        companion: None,
                        outcome: Outcome {
                            domain,
                            cleanup: false,
                        },
                        public: true,
                    },
                );
            }
        }
        // A helper is safe only once the recipient of its controls is known.
        loop {
            let before = plan.projections.len();
            for (key, candidate) in &candidates {
                if plan.projections.contains_key(key) {
                    continue;
                }
                let mut pass = Project {
                    targets: &plan.targets,
                    owner: &key.0,
                    callees: BTreeSet::new(),
                };
                if let Some((clauses, outcome)) = pass.clauses(candidate.clauses) {
                    plan.projections.insert(
                        key.clone(),
                        Projection {
                            clauses,
                            callees: pass.callees,
                        },
                    );
                    plan.targets.insert(
                        key.clone(),
                        Target {
                            companion: Some(candidate.name.clone()),
                            outcome,
                            public: candidate.public,
                        },
                    );
                }
            }
            if before == plan.projections.len() {
                break;
            }
        }
        let mut keep = BTreeSet::new();
        while let Some(key) = roots.pop_first() {
            if let Some(projected) = plan.projections.get(&key)
                && keep.insert(key)
            {
                roots.extend(projected.callees.iter().cloned());
            }
        }
        plan.projections.retain(|key, _| keep.contains(key));
        plan
    }

    pub(super) fn lower(
        &self,
        f: &Function,
        refs: &mut Lowering,
    ) -> Result<Option<Function>, String> {
        if f.arity != 3 || self.projections.is_empty() {
            return Ok(None);
        }
        let key = (refs.module.clone(), f.name.clone());
        let Some(projected) = self.projections.get(&key) else {
            return Ok(None);
        };
        let target = &self.targets[&key];
        let name = target
            .companion
            .as_deref()
            .ok_or("missing delegation companion")?;
        let id = format!("{}.{name}/1", f.module);
        let body = patterns::implementation(&projected.clauses, 1, &id, &f.span, refs)?;
        let mut companion = function(&refs.module, name, 1, f.span.clone(), body);
        companion.lifted = true;
        companion.public = f.public;
        if enumerable::implementation(&refs.module) && f.name == "reduce" && f.public {
            companion.enumerable_source = Some(target.outcome.domain);
            if target.outcome.cleanup {
                companion.enumerable_completion = Some(EnumerableCompletion::Always);
            }
        } else {
            companion.enumerable_origin = Some(f.name.clone());
        }
        Ok(Some(companion))
    }
}
