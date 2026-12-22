//! Map collectors can forward input pairs unchanged or select a
//! configured value by pattern. Only unconditional writes can erase
//! the original receiver under a seed key.
use super::{ExprKind, MatchCheck, MatchStep, Source, Sources, Trace, TypedExpr, insert, lookup};
use crate::compare::Comparison;
use crate::shapes::TypeKey;

pub(super) enum Yield<'a> {
    Identity,
    Constant(&'a str),
    Renamed(Option<&'a str>, &'a str),
    Other,
}

pub(super) fn projection(body: &TypedExpr, input: Option<u32>) -> Yield<'_> {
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
            let ExprKind::Compare(Comparison::Equal | Comparison::ExactEqual, left, right) =
                &condition.kind
            else {
                return Yield::Other;
            };
            let atom = if original(left, Some(0)) {
                right
            } else if original(right, Some(0)) {
                left
            } else {
                return Yield::Other;
            };
            let ExprKind::Atom(name) = &atom.kind else {
                return Yield::Other;
            };
            (&body.kind, Some(name.as_str()))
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
    if clause.checks.is_empty()
        && filter.is_none()
        && let ExprKind::Tuple(fields) = &value.kind
        && let [key, data] = fields.as_slice()
        && let ExprKind::Atom(name) = &key.kind
        && matches!(data.kind, ExprKind::Atom(_))
    {
        return Yield::Constant(name);
    }
    if clause.checks.is_empty() && original(value, None) {
        return match filter {
            Some(name) => Yield::Renamed(Some(name), name),
            None => Yield::Identity,
        };
    }
    if let ExprKind::Tuple(fields) = &value.kind
        && let [key, data] = fields.as_slice()
        && original(data, Some(1))
    {
        if clause.checks.is_empty() && original(key, Some(0)) {
            return match filter {
                Some(name) => Yield::Renamed(Some(name), name),
                None => Yield::Identity,
            };
        }
        let ExprKind::Atom(dest) = &key.kind else {
            return Yield::Other;
        };
        if clause.checks.is_empty() {
            return Yield::Renamed(filter, dest);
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
        args: &[TypedExpr],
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
        if let Some(summary) = self.known.get(id)
            && !summary.receivers.is_empty()
        {
            let mut item = Sources::new();
            if let Some(entries) = self.ordered(self.literal(source).unwrap_or(source), incoming) {
                for (keys, values) in entries.iter() {
                    item.extend(super::pair(0, keys.clone()));
                    item.extend(super::pair(1, values.clone()));
                }
            } else {
                let values = lookup(incoming, &Sources::from([Source::Unknown]), self.paths);
                item.extend(super::pair(1, values));
            }
            let mut args = captures.to_vec();
            args.push(item);
            for (receiver, &span) in &summary.receivers {
                for origin in receiver.resolve(&args, self.paths) {
                    self.receivers.entry(origin).or_insert(span);
                }
            }
        }
        projection(&function.body, Some(*input))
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
            Yield::Renamed(key, dest) => {
                let target = Sources::from([Source::Literal(dest.into())]);
                let source = self.literal(source).unwrap_or(source);
                // A list writes the last matching value. Map iteration has
                // no portable ordering when several fields can match.
                if !matches!(source.kind, ExprKind::Map(_))
                    && let Some(entries) = self.ordered(source, &incoming)
                {
                    for (keys, values) in entries.iter() {
                        if let Some(name) = key {
                            if let Some(Source::Literal(candidate)) = keys.first()
                                && keys.len() == 1
                            {
                                if candidate != name {
                                    continue;
                                }
                            } else {
                                let possible = insert(Sources::new(), keys, values.clone(), layout);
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
                    return seed;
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
                    .is_some_and(|items| !items.is_empty())
                {
                    super::without(seed, &Sources::from([Source::Literal(name.into())]))
                } else {
                    seed
                }
            }
            Yield::Other => seed,
        }
    }

    fn ordered(
        &self,
        source: &TypedExpr,
        incoming: &Sources,
    ) -> Option<std::borrow::Cow<'_, [(Sources, Sources)]>> {
        if let Some(entries) = self.entries.get(&std::ptr::from_ref(source)) {
            return Some(std::borrow::Cow::Borrowed(entries));
        }
        let Source::Cell(cell, None, path) = incoming.first()? else {
            return None;
        };
        if incoming.len() != 1 || !path.is_empty() {
            return None;
        }
        let keys = self.paths.ordered_keys(*cell)?;
        Some(std::borrow::Cow::Owned(
            keys.iter()
                .enumerate()
                .map(|(position, key)| {
                    let field = Sources::from([Source::Literal(key.clone())]);
                    let pair = Sources::from([Source::Cell(*cell, Some(position), Vec::new())]);
                    let values = lookup(&pair, &field, self.paths);
                    (field, values)
                })
                .collect(),
        ))
    }

    // Reuse the facts from the original binding, not the variables at
    // this use. A map takes the last entry for each key.
    pub(super) fn overlay(
        &self,
        source: &'a TypedExpr,
        incoming: Sources,
        mut seed: Sources,
        layout: TypeKey,
    ) -> Sources {
        let source = self.literal(source).unwrap_or(source);
        if let Some(entries) = self.ordered(source, &incoming) {
            for (keys, values) in entries.iter() {
                seed = insert(seed, keys, values.clone(), layout);
            }
            return seed;
        }
        seed.extend(incoming);
        seed
    }
}
