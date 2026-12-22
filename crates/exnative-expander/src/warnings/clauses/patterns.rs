//! Earlier clauses hide a pattern only within the same matching branch.
//! A variable between two literals splits their group. Once a branch
//! accepts every remaining field, OTP reports the first dropped clause.
use super::{BTreeMap, BTreeSet, Term, atom, list, meta, small, triple};
use exnative_syntax::etf::encode;

#[derive(Eq, Ord, PartialEq, PartialOrd)]
enum Part {
    Any,
    Literal(Vec<u8>),
    Tuple(usize),
    Cons,
    Map(Vec<Vec<u8>>),
    Bits(Vec<u8>),
}

#[derive(Default)]
struct Branch {
    children: BTreeMap<Part, usize>,
    complete: Option<i64>,
    reported: bool,
}

#[derive(Default)]
pub(super) struct Patterns(Vec<Branch>);

impl Patterns {
    fn observe(&mut self, args: &[Term], line: i64, unguarded: bool) -> Option<i64> {
        let mut pattern = Pattern::default();
        if !args.iter().all(|arg| pattern.push(arg)) {
            // A pattern we cannot classify can split a run of equal values.
            self.0.clear();
            return None;
        }
        if self.0.is_empty() {
            self.0.push(Branch::default());
        }
        let mut node = 0;
        // Only a guard-free match can finish a branch. Keep trailing
        // wildcards of a guarded clause so they still split literal runs.
        if unguarded && !pattern.repeated {
            while matches!(pattern.parts.last(), Some(Part::Any)) {
                pattern.parts.pop();
            }
        }
        for part in pattern.parts {
            let branch = &self.0[node];
            if branch.complete.is_some() {
                break;
            }
            if let Some((previous, &child)) = branch.children.last_key_value() {
                let split = match (previous, &part) {
                    (Part::Any, Part::Any) => false,
                    (Part::Any, _) | (_, Part::Any) => true,
                    (Part::Map(keys), Part::Map(next)) if keys != next => {
                        // A completed map branch constrains only the presence
                        // of its keys. Extra keys cannot change that match.
                        if self.0[child].complete.is_some()
                            && keys.iter().all(|key| next.binary_search(key).is_ok())
                        {
                            node = child;
                            break;
                        }
                        true
                    }
                    (Part::Bits(_), Part::Bits(_)) => previous != &part,
                    (Part::Bits(_), Part::Map(_)) => true,
                    _ => false,
                };
                if split {
                    self.0[node].children.clear();
                }
            }
            let next = self.0.len();
            node = *self.0[node].children.entry(part).or_insert(next);
            if node == next {
                self.0.push(Branch::default());
            }
        }
        let branch = &mut self.0[node];
        if let Some(previous) = branch.complete {
            return (!std::mem::replace(&mut branch.reported, true)).then_some(previous);
        }
        if unguarded && !pattern.repeated {
            branch.complete = Some(line);
        }
        None
    }
}

#[derive(Default)]
struct Pattern {
    parts: Vec<Part>,
    bound: BTreeSet<i64>,
    repeated: bool,
}

impl Pattern {
    fn push(&mut self, term: &Term) -> bool {
        if let Some((op, _, args)) = triple(term)
            && let Some((dot, _, target)) = triple(op)
            && atom(dot) == Some(".")
            && let Some([module, sign]) = list(target)
            && atom(module) == Some("erlang")
            && let Some([value]) = list(args)
            && meta::is_number(value)
        {
            return match atom(sign) {
                Some("-") => self.push(&meta::negate(value)),
                Some("+") => self.push(value),
                _ => false,
            };
        }
        if let Some((Term::Atom(name), at, context)) = triple(term) {
            if atom(context).is_some() {
                if name != "_" {
                    let Some(version) = small(meta::get(at, "version")) else {
                        return false;
                    };
                    self.repeated |= !self.bound.insert(version);
                }
                self.parts.push(Part::Any);
                return true;
            }
            let Some(fields) = list(context) else {
                return false;
            };
            return match name.as_str() {
                "{}" => self.tuple(fields),
                "%{}" => self.map(fields),
                "=" => self.alias(fields),
                "<<>>" => self.binary(fields),
                _ => false,
            };
        }
        match term {
            Term::Tuple(fields) => self.tuple(fields),
            Term::List { items, tail: None } => {
                for item in items {
                    self.parts.push(Part::Cons);
                    if let Some((op, _, context)) = triple(item)
                        && atom(op) == Some("|")
                        && let Some([head, tail]) = list(context)
                    {
                        return self.push(head) && self.push(tail);
                    }
                    if !self.push(item) {
                        return false;
                    }
                }
                self.parts.push(Part::Literal(encode(&Term::list(vec![]))));
                true
            }
            Term::List { .. } | Term::Map(_) => false,
            _ => {
                self.parts.push(Part::Literal(encode(term)));
                true
            }
        }
    }

    fn tuple(&mut self, fields: &[Term]) -> bool {
        self.parts.push(Part::Tuple(fields.len()));
        fields.iter().all(|field| self.push(field))
    }

    fn alias(&mut self, fields: &[Term]) -> bool {
        let [left, right] = fields else { return false };
        for (binding, value) in [(left, right), (right, left)] {
            if triple(binding).is_some_and(|(_, _, context)| atom(context).is_some()) {
                if !self.push(binding) {
                    return false;
                }
                self.parts.pop();
                return self.push(value);
            }
        }
        false
    }

    fn map(&mut self, fields: &[Term]) -> bool {
        let mut pairs = BTreeMap::new();
        for field in fields {
            let Term::Tuple(pair) = field else {
                return false;
            };
            let [key, value] = pair.as_slice() else {
                return false;
            };
            if !matches!(key, Term::Atom(_) | Term::Integer(_) | Term::Binary(_))
                || pairs.insert(encode(key), value).is_some()
            {
                return false;
            }
        }
        self.parts.push(Part::Map(pairs.keys().cloned().collect()));
        pairs.values().all(|value| self.push(value))
    }

    fn binary(&mut self, segments: &[Term]) -> bool {
        let mut specs = Vec::new();
        let mut values = Vec::new();
        for segment in segments {
            let Some((op, _, arguments)) = triple(segment) else {
                return false;
            };
            let Some([value, spec]) = list(arguments) else {
                return false;
            };
            if atom(op) != Some("::") {
                return false;
            }
            let Some(spec) = bit_spec(spec) else {
                return false;
            };
            specs.push(spec);
            values.push(value);
        }
        self.parts.push(Part::Bits(encode(&Term::list(specs))));
        values.into_iter().all(|value| self.push(value))
    }
}

fn bit_spec(spec: &Term) -> Option<Term> {
    if matches!(spec, Term::Integer(_) | Term::Atom(_)) {
        return Some(spec.clone());
    }
    let (op, at, args) = triple(spec)?;
    if meta::get(at, "version").is_some() {
        return None;
    }
    let args = if atom(args).is_some() {
        args.clone()
    } else {
        Term::list(list(args)?.iter().map(bit_spec).collect::<Option<_>>()?)
    };
    Some(Term::tuple(vec![op.clone(), args]))
}

impl Patterns {
    pub(super) fn check(&mut self, e: &super::Env, at: &Term, args: &[Term], unguarded: bool) {
        if let Some(line) = self.observe(args, meta::line(at), unguarded)
            && !meta::is_true(at, "generated")
        {
            e.warnings.borrow_mut().checker.push(super::CheckerWarning {
                line: meta::line(at),
                column: small(meta::get(at, "column")),
                message: format!("this clause cannot match because a previous clause at line {line} matches the same pattern as this clause"),
                reason: None,
                missing_require: None,
            });
        }
    }
}
