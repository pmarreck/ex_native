//! Map collectors can forward input pairs unchanged or select a
//! configured value by pattern. Only unconditional writes can erase
//! the original receiver under a seed key.
mod excluded;
use super::{ExprKind, MatchCheck, MatchStep, Source, Sources, Trace, TypedExpr, insert, lookup};
use crate::compare::Comparison;
use crate::shapes::TypeKey;

type Entries<'a> = std::borrow::Cow<'a, [(Sources, Sources)]>;

pub(super) enum Yield<'a> {
    Identity,
    Constant(&'a str),
    Renamed(Option<&'a str>, &'a str),
    Filtered(Sources, Option<&'a str>),
    Except(Sources, Option<&'a str>),
    Other,
}

pub(super) fn projection<'a>(
    functions: &'a std::collections::BTreeMap<super::FunctionId, super::LoweredFunction>,
    body: &'a TypedExpr,
    input: Option<u32>,
    selector: impl Fn(&TypedExpr) -> Sources,
) -> Yield<'a> {
    let filtered = |(expr, exclude): (&'a TypedExpr, bool), dest: Option<&'a str>| match &expr.kind
    {
        _ if exclude => Yield::Except(selector(expr), dest),
        ExprKind::Atom(key) => Yield::Renamed(Some(key), dest.unwrap_or(key)),
        _ => Yield::Filtered(selector(expr), dest),
    };
    let ExprKind::Case {
        subjects, clauses, ..
    } = &body.kind
    else {
        // :maps.from_list/1 has no generator pattern.
        return match &body.kind {
            ExprKind::ForYield { value, .. } if matches!(value.kind, ExprKind::ForItem { .. }) => {
                Yield::Identity
            }
            ExprKind::Variable(id) if Some(*id) == input => Yield::Identity,
            _ => Yield::Other,
        };
    };
    let [item] = subjects.as_slice() else {
        return Yield::Other;
    };
    let [clause] = clauses.as_slice() else {
        return Yield::Other;
    };
    let original_subject = match item.kind {
        ExprKind::ForItem { .. } => input.is_none(),
        ExprKind::Variable(id) => Some(id) == input,
        _ => false,
    };
    if !original_subject || !clause.guards.is_empty() {
        return Yield::Other;
    }
    let original = |value: &TypedExpr, field: Option<usize>| {
        let ExprKind::Variable(id) = value.kind else {
            return false;
        };
        clause.bindings.iter().any(|(version, binding)| {
            if *version != id {
                return false;
            }
            let ExprKind::CaseValue { subject: 0, steps } = &binding.kind else {
                return false;
            };
            match (field, steps.as_slice()) {
                (None, []) => true,
                (Some(index), [MatchStep::Field(actual)]) => index == *actual,
                _ => false,
            }
        })
    };
    let (body, filter) = match &clause.body.kind {
        ExprKind::ForFilter { condition, body } if clause.checks.is_empty() => {
            // An equality test against an atom selects exactly one key
            // with either numeric comparison mode.
            let ExprKind::Compare(comparison, left, right) = &condition.kind else {
                return Yield::Other;
            };
            if !comparison.equality() {
                return Yield::Other;
            }
            let atom = if original(left, Some(0)) {
                right
            } else if original(right, Some(0)) {
                left
            } else {
                return Yield::Other;
            };
            (&body.kind, Some((atom.as_ref(), comparison.negated())))
        }
        body => (body, None),
    };
    let value = match body {
        ExprKind::ForYield { value, .. } => value.as_ref(),
        _ if input.is_some() => &clause.body,
        _ => return Yield::Other,
    };
    let value = if let ExprKind::Block(steps) = &value.kind
        && let Some(last) = steps.last()
    {
        last
    } else {
        value
    };
    let pair = returned_pair(value, functions);
    if clause.checks.is_empty()
        && filter.is_none()
        && let Some((key, data)) = pair
        && let ExprKind::Atom(name) = &key.kind
        && matches!(data.kind, ExprKind::Atom(_))
    {
        return Yield::Constant(name);
    }
    if clause.checks.is_empty() && original(value, None) {
        return match filter {
            Some(expr) => filtered(expr, None),
            None => Yield::Identity,
        };
    }
    if let Some((key, data)) = pair
        && original(data, Some(1))
    {
        if clause.checks.is_empty() && original(key, Some(0)) {
            return match filter {
                Some(expr) => filtered(expr, None),
                None => Yield::Identity,
            };
        }
        let ExprKind::Atom(dest) = &key.kind else {
            return Yield::Other;
        };
        if clause.checks.is_empty() {
            return match filter {
                Some(expr) => filtered(expr, Some(dest)),
                None => Yield::Renamed(None, dest),
            };
        }
        if let [MatchCheck::Predicate(check)] = clause.checks.as_slice()
            && let ExprKind::Compare(Comparison::ExactEqual, field, atom) = &check.kind
            && let ExprKind::CaseValue { subject: 0, steps } = &field.kind
            && matches!(steps.as_slice(), [MatchStep::Field(0)])
            && let ExprKind::Atom(src) = &atom.kind
        {
            return Yield::Renamed(Some(src), dest);
        }
    }
    Yield::Other
}

impl<'a> Trace<'a, '_> {
    // Only a single unary transform can guarantee an overwrite. The
    // transform body is already lowered and is never evaluated here.
    pub(super) fn transform(
        &mut self,
        args: &'a [TypedExpr],
        source: &'a TypedExpr,
        incoming: &Sources,
        captures: &[Sources],
    ) -> Yield<'a> {
        use crate::shapes::Shape;
        let [callback] = args else {
            return Yield::Identity;
        };
        let Some(Shape::Function { id, .. } | Shape::Closure { id, .. }) =
            self.shapes.get(callback.ty)
        else {
            return Yield::Other;
        };
        let Some(function) = self.functions.get(id) else {
            use crate::analysis::Adapter;
            return match Adapter::from_call(id) {
                Some(Adapter::FunctionIdentity) => Yield::Identity,
                _ => Yield::Other,
            };
        };
        let Some((input, _)) = function.params.last() else {
            return Yield::Other;
        };
        if function.params.len() != captures.len() + 1 {
            return Yield::Other;
        }
        // Calls within the transform see every pair, even the ones
        // whose result is later overwritten in the collected map.
        self.dependencies.insert(id.clone());
        if let Some(summary) = self.known.get(id)
            && !summary.receivers.is_empty()
        {
            let mut item = Sources::new();
            if let Some(entries) = self.ordered(self.literal(source).unwrap_or(source), incoming) {
                for (keys, values) in entries.iter().flat_map(|group| group.iter()) {
                    item.extend(super::pair(0, keys.clone()));
                    item.extend(super::pair(1, values.clone()));
                }
            } else {
                let values = lookup(incoming, &Sources::from([Source::Unknown]), self.paths);
                item.extend(super::pair(1, values));
            }
            let mut args = captures.to_vec();
            args.push(item);
            // The captured list still has its original ordering. A
            // Map.new inside the callback must see the same last
            // duplicate as a direct call with that argument.
            let fields = match self.literal(callback).map(|expr| &expr.kind) {
                Some(ExprKind::Tuple(fields)) => fields.as_slice(),
                _ => &[],
            };
            for ((receiver, site), &span) in &summary.receivers {
                let origins = self.instantiate(receiver, fields, &args);
                for origin in origins {
                    self.receivers.entry((origin, *site)).or_insert(span);
                }
            }
        }
        projection(self.functions, &function.body, Some(*input), |_| {
            Sources::from([Source::Unknown])
        })
    }

    pub(super) fn collected(
        &self,
        source: &'a TypedExpr,
        projection: Yield<'_>,
        incoming: Sources,
        mut seed: Sources,
        layout: TypeKey,
    ) -> Sources {
        match projection {
            Yield::Identity => self.overlay(source, incoming, seed, layout),
            Yield::Except(keys, dest) => {
                let source = self.literal(source).unwrap_or(source);
                if !matches!(source.kind, ExprKind::Map(_))
                    && let Some(entries) = self.ordered(source, &incoming)
                {
                    return excluded::collect(entries, &keys, dest, &seed, layout);
                }
                let kept = super::without(incoming, &keys);
                if let Some(name) = dest {
                    let target = Sources::from([Source::Literal(name.into())]);
                    let values = lookup(&kept, &Sources::from([Source::Unknown]), self.paths);
                    seed.extend(insert(Sources::new(), &target, values, layout));
                } else {
                    seed.extend(kept);
                }
                seed
            }
            Yield::Filtered(keys, dest) => {
                // A singleton choice is as strong as a literal. If its key
                // occurs, the seeded value cannot survive this branch.
                if let Some(Source::Literal(name)) = keys.first().filter(|_| keys.len() == 1) {
                    return self.collected(
                        source,
                        Yield::Renamed(Some(name), dest.unwrap_or(name)),
                        incoming,
                        seed,
                        layout,
                    );
                }
                // Equality keeps every occurrence of the chosen key. The
                // collector therefore sees the last one. A key can also be
                // absent, in which case the original seed survives.
                let table = self.overlay(source, incoming, Sources::new(), layout);
                for key in keys {
                    if dest.is_none() && matches!(key, Source::Unknown) {
                        seed.extend(table.iter().cloned());
                    } else {
                        let key = Sources::from([key]);
                        let selected = lookup(&table, &key, self.paths);
                        let names = dest
                            .map(|name| Sources::from([Source::Literal(name.into())]))
                            .unwrap_or(key);
                        seed.extend(insert(Sources::new(), &names, selected, layout));
                    }
                }
                seed
            }
            Yield::Renamed(key, dest) => {
                let target = Sources::from([Source::Literal(dest.into())]);
                let source = self.literal(source).unwrap_or(source);
                // A list writes the last matching value. Map iteration has
                // no portable ordering when several fields can match.
                if !matches!(source.kind, ExprKind::Map(_))
                    && let Some(entries) = self.ordered(source, &incoming)
                {
                    let mut results = Sources::new();
                    for branch in entries {
                        let mut seed = seed.clone();
                        for (keys, values) in branch.iter() {
                            if let Some(name) = key {
                                if let Some(Source::Literal(candidate)) = keys.first()
                                    && keys.len() == 1
                                {
                                    if candidate != name {
                                        continue;
                                    }
                                } else {
                                    let possible =
                                        insert(Sources::new(), keys, values.clone(), layout);
                                    let selected = lookup(
                                        &possible,
                                        &Sources::from([Source::Literal(name.into())]),
                                        self.paths,
                                    );
                                    seed.extend(insert(Sources::new(), &target, selected, layout));
                                    continue;
                                }
                            }
                            seed = insert(seed, &target, values.clone(), layout);
                        }
                        results.extend(seed);
                    }
                    return results;
                }
                let field = key.map_or(Source::Unknown, |name| Source::Literal(name.into()));
                let values = lookup(&incoming, &Sources::from([field]), self.paths);
                seed.extend(insert(Sources::new(), &target, values, layout));
                seed
            }
            Yield::Constant(name) => {
                let source = self.literal(source).unwrap_or(source);
                if self
                    .ordered(source, &incoming)
                    .is_some_and(|orders| orders.iter().all(|items| !items.is_empty()))
                {
                    super::without(seed, &Sources::from([Source::Literal(name.into())]))
                } else {
                    seed
                }
            }
            Yield::Other => seed,
        }
    }

    fn ordered(&self, source: &TypedExpr, incoming: &Sources) -> Option<Vec<Entries<'_>>> {
        if let Some(entries) = self.entries.get(&std::ptr::from_ref(source)) {
            return Some(vec![std::borrow::Cow::Borrowed(entries)]);
        }
        self.cell_entries(incoming)
    }

    fn cell_entries(&self, incoming: &Sources) -> Option<Vec<Entries<'_>>> {
        #[cfg(feature = "independent")]
        if let Some(lists) = Source::local_pairs(incoming) {
            return Some(lists.into_iter().map(std::borrow::Cow::Owned).collect());
        }
        let Source::Cell(cell, None, path, site) = incoming.first()? else {
            return None;
        };
        if incoming.len() != 1 {
            return None;
        }
        let prefix = path
            .iter()
            .map(|key| key.literal())
            .collect::<Option<Vec<_>>>()?;
        let mut position = 0;
        Some(
            self.paths
                .orders(*cell, &prefix)?
                .into_iter()
                .map(|keys| {
                    std::borrow::Cow::Owned(
                        keys.iter()
                            .map(|key| {
                                let field = Sources::from([Source::Literal(key.clone())]);
                                let pair = Sources::from([Source::Cell(
                                    *cell,
                                    Some(super::super::sources::Position::Row(position)),
                                    path.clone(),
                                    *site,
                                )]);
                                position += 1;
                                let values = lookup(&pair, &field, self.paths);
                                (field, values)
                            })
                            .collect(),
                    )
                })
                .collect(),
        )
    }

    // Reuse the facts from the original binding, not the variables at
    // this use. A map takes the last entry for each key.
    pub(super) fn overlay(
        &self,
        source: &'a TypedExpr,
        incoming: Sources,
        seed: Sources,
        layout: TypeKey,
    ) -> Sources {
        self.overlay_argument(Some(source), incoming, seed, layout)
    }

    pub(super) fn overlay_argument(
        &self,
        source: Option<&'a TypedExpr>,
        incoming: Sources,
        mut seed: Sources,
        layout: TypeKey,
    ) -> Sources {
        let entries = match source {
            Some(expr) => self.ordered(self.literal(expr).unwrap_or(expr), &incoming),
            None => self.cell_entries(&incoming),
        };
        if let Some(entries) = entries {
            let mut results = Sources::new();
            for branch in entries {
                let mut branch_seed = seed.clone();
                for (keys, values) in branch.iter() {
                    branch_seed = insert(branch_seed, keys, values.clone(), layout);
                }
                results.extend(branch_seed);
            }
            return results;
        }
        if seed.is_empty()
            && incoming.len() == 1
            && let Some(Source::Parameter(index, keys)) = incoming.first()
            // A lookup can return nil. Only the list alternative has
            // ordered pairs to collect when the parameter is resolved.
            && source.is_none_or(|expr| self.shapes.alternatives(&expr.ty).iter()
                    .any(|ty| self.shapes.list_element(*ty).is_some()))
        {
            return Sources::from([Source::Collected(*index, keys.clone(), layout, Vec::new())]);
        }
        seed.extend(incoming.into_iter().map(|source| match source {
            Source::Cell(
                cell,
                pos @ (None
                | Some(
                    super::super::sources::Position::Collected(_)
                    | super::super::sources::Position::Row(_)
                    | super::super::sources::Position::RowCollected(..),
                )),
                keys,
                site,
            ) => {
                use super::super::sources::Position;
                let Some(bit) = Position::collected_bit(keys.len()) else {
                    return Source::Unknown;
                };
                let next = match pos {
                    Some(Position::Row(row)) => Position::RowCollected(row, bit),
                    Some(Position::RowCollected(row, bits)) => {
                        Position::RowCollected(row, bits | bit)
                    }
                    Some(Position::Collected(bits)) => Position::Collected(bits | bit),
                    _ => Position::Collected(bit),
                };
                Source::Cell(cell, Some(next), keys, site)
            }
            other => other,
        }));
        seed
    }
}

// A helper can construct the same key/value pair as an inline
// comprehension. Substitute only direct parameters and literal atoms.
// Variable versions in the helper belong to a separate scope.
fn returned_pair<'a>(
    mut expr: &'a TypedExpr,
    functions: &'a std::collections::BTreeMap<super::FunctionId, super::LoweredFunction>,
) -> Option<(&'a TypedExpr, &'a TypedExpr)> {
    use std::collections::{BTreeMap, BTreeSet};
    let mut seen = BTreeSet::new();
    let mut scope: Option<BTreeMap<u32, &'a TypedExpr>> = None;
    loop {
        let resolve = |arg: &'a TypedExpr| match (&scope, &arg.kind) {
            (None, _) | (_, ExprKind::Atom(_)) => Some(arg),
            (Some(bindings), ExprKind::Variable(id)) => bindings.get(id).copied(),
            _ => None,
        };
        match &expr.kind {
            ExprKind::Tuple(fields) => {
                let [key, value] = fields.as_slice() else {
                    return None;
                };
                return Some((resolve(key)?, resolve(value)?));
            }
            ExprKind::Call(id, args) if seen.insert(id) => {
                let callee = functions.get(id)?;
                if args.len() != callee.params.len() {
                    return None;
                }
                scope = Some(
                    callee
                        .params
                        .iter()
                        .zip(args)
                        .filter_map(|((version, _), arg)| Some((*version, resolve(arg)?)))
                        .collect(),
                );
                expr = &callee.body;
            }
            _ => return None,
        }
    }
}
