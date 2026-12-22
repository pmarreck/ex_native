//! Resolve the effects of a call even when the returned container
//! has a more precise rule than the callee's generic return summary.
use super::{FunctionId, Sources, Trace, TypedExpr, insert, lookup, pair, without};

// Keep snapshot identity and the backwards demand proof in agreement.
#[cfg(feature = "independent")]
pub(super) fn direct_getter(body: &TypedExpr) -> Option<usize> {
    if let super::ExprKind::EnvRead { cell, present, .. } = &body.kind
        && matches!(present.kind, super::ExprKind::EnvValue)
    {
        Some(*cell)
    } else {
        None
    }
}

// A bounded app/key lookup can lower to a single arm guarded by
// exact atom checks. All effects still occur in the caller's arguments.
// Multiple arms do not prove a unique configuration cell.
#[cfg(feature = "independent")]
pub(super) fn snapshot_getter(body: &TypedExpr) -> Option<usize> {
    use super::ExprKind;
    use crate::analysis::{Comparison, MatchCheck};
    let ExprKind::Case {
        subjects, clauses, ..
    } = &body.kind
    else {
        return direct_getter(body);
    };
    let [clause] = clauses.as_slice() else {
        return None;
    };
    if !clause.guards.is_empty()
        || !clause.bindings.is_empty()
        || !subjects
            .iter()
            .all(|value| matches!(value.kind, ExprKind::Variable(_) | ExprKind::Atom(_)))
    {
        return None;
    }
    for check in &clause.checks {
        let MatchCheck::Predicate(test) = check else {
            return None;
        };
        let ExprKind::Compare(Comparison::ExactEqual, left, right) = &test.kind else {
            return None;
        };
        if !matches!(&left.kind, ExprKind::CaseValue { steps, .. } if steps.is_empty())
            || !matches!(right.kind, ExprKind::Atom(_))
        {
            return None;
        }
    }
    if matches!(&clause.body.kind, ExprKind::EnvRead { absent: Some(value), .. }
        if matches!(value.kind, ExprKind::CaseValue { .. }))
    {
        return None;
    }
    direct_getter(&clause.body)
}

// get_env/3 evaluates its argument before the read. A helper whose
// only subject is a parameter can use the caller's already evaluated
// value without moving a read across effects in the helper body.
#[cfg(feature = "independent")]
pub(super) fn forwarded_default(body: &TypedExpr) -> Option<(usize, &TypedExpr)> {
    use super::ExprKind;
    let ExprKind::Case {
        subjects, clauses, ..
    } = &body.kind
    else {
        return None;
    };
    let ([input], [clause]) = (subjects.as_slice(), clauses.as_slice()) else {
        return None;
    };
    if !matches!(input.kind, ExprKind::Variable(_))
        || !clause.guards.is_empty()
        || !clause.checks.is_empty()
        || !clause.bindings.is_empty()
    {
        return None;
    }
    let cell = direct_getter(&clause.body)?;
    if let ExprKind::EnvRead {
        absent: Some(value),
        ..
    } = &clause.body.kind
        && matches!(&value.kind, ExprKind::CaseValue { subject: 0, steps } if steps.is_empty())
    {
        return Some((cell, input));
    }
    None
}

impl<'a> Trace<'a, '_> {
    #[cfg(feature = "independent")]
    pub(super) fn traces_reads(&self, cell: usize) -> bool {
        // Reuse the same getter identities in the final receiver pass
        // when an earlier snapshot has its own keyword order.
        self.writes.is_some()
            || self.paths.saved_reads.contains_key(&cell)
            || self.paths.row_sources.contains_key(&cell)
            || self.paths.leading.contains_key(&cell)
    }

    // Preserve the invocation as the read site when a writer can
    // change the list. Both the call and a forwarded append use it.
    #[cfg(feature = "independent")]
    pub(super) fn snapshot_source(&self, cell: usize, expr: &TypedExpr) -> Option<Sources> {
        let tracked = self.traces_reads(cell);
        (tracked || self.paths.fixed_length(cell).is_some()).then(|| {
            Sources::from([super::Source::Cell(
                cell,
                None,
                Vec::new(),
                tracked.then(|| std::ptr::from_ref(expr)),
            )])
        })
    }

    // Identify a snapshot taken on entry. A wrapper with no arguments
    // can forward its callee's read at the same point. Do not move reads
    // across argument evaluation or an earlier statement in the body.
    #[cfg(feature = "independent")]
    fn projected_read(&self, id: &FunctionId) -> Option<*const TypedExpr> {
        use super::ExprKind;
        let body = &self.functions.get(id)?.body;
        let input = match &body.kind {
            ExprKind::Call(_, args) if args.is_empty() => body,
            ExprKind::Call(target, args) if self.functions.get(target)?.native_keyword_fetch => {
                args.first()?
            }
            ExprKind::KeywordGet { list, .. } => list.as_ref(),
            _ => return None,
        };
        (direct_getter(input).is_some()
            || matches!(&input.kind, ExprKind::Call(_, args) if args.is_empty()))
        .then(|| std::ptr::from_ref(input))
    }

    pub(super) fn call(
        &mut self,
        id: &FunctionId,
        inputs: &'a [TypedExpr],
        args: &[Sources],
        expr: &TypedExpr,
    ) -> Sources {
        let layout = expr.ty.canonical_key();
        self.dependencies.insert(id.clone());
        let callee = self.known.get(id);
        let collects_map = self.functions.get(id).is_some_and(|f| f.native_map_into)
            && inputs.get(1).is_some_and(|seed| {
                let types = self.shapes.alternatives(&seed.ty);
                !types.is_empty()
                    && types.iter().all(|&ty| {
                        matches!(self.shapes.get(ty), Some(crate::shapes::Shape::Map(..)))
                    })
            });

        if let Some(callee) = callee {
            #[cfg(feature = "independent")]
            for (kind, reasons) in &callee.escaping {
                for reason in reasons {
                    let values = self.instantiate(reason, inputs, args);
                    self.protected
                        .escaping
                        .entry(*kind)
                        .or_default()
                        .extend(values);
                }
            }
            #[cfg(feature = "independent")]
            if self.writes.is_some() {
                let writer = super::writes::heads::writer(self.functions, id);
                for (cell, source, site) in &callee.writes {
                    let values = self.instantiate(source, inputs, args);
                    let mut site = *site;
                    if let Some(writer) = &writer
                        && std::ptr::eq(writer.store, site.store)
                    {
                        site.caller = Some(std::ptr::from_ref(expr));
                        self.writer_argument(writer, inputs, args, expr, &mut site);
                    }
                    self.record(*cell, site, values);
                }
            }
            #[cfg(feature = "independent")]
            for (name, sources) in &callee.sent.registered {
                for source in sources {
                    let pids = self.instantiate(source, inputs, args);
                    self.sent
                        .registered
                        .entry(name.clone())
                        .or_default()
                        .extend(pids);
                }
            }
            #[cfg(feature = "independent")]
            if callee.sent.receives {
                self.forward(id);
            }
            #[cfg(feature = "independent")]
            for ((destination, event), sources) in &callee.sent.events {
                for source in sources {
                    let values = self.instantiate(source, inputs, args);
                    for recipient in self.recipient_argument(destination, inputs, args) {
                        use super::{delivery::Recipient, server::Event};
                        let route = match (recipient, *event) {
                            (Recipient::Caller(site, ty), Event::Explicit) => {
                                (Recipient::Server(site), Event::Reply(ty))
                            }
                            other => other,
                        };
                        self.sent
                            .events
                            .entry(route)
                            .or_default()
                            .extend(values.iter().cloned());
                    }
                }
            }
            #[cfg(feature = "independent")]
            for (route, sources) in &callee.sent.messages {
                for source in sources {
                    let values = self.instantiate(source, inputs, args);
                    for recipient in self.recipient_argument(&route.0, inputs, args) {
                        self.sent
                            .messages
                            .entry((recipient, route.1.clone()))
                            .or_default()
                            .extend(values.iter().cloned());
                    }
                }
            }
            // A local Enum.into transform receives its captures as
            // separate arguments below. Replaying those same captures as
            // anonymous tuple fields through the generic collection helper
            // loses keyword ordering. Retain the full closure for writes,
            // transfers and messages, including :sys.replace_state.
            #[cfg(feature = "independent")]
            let receiver_args = if args.len() > inputs.len()
                && inputs.len() == 3
                && collects_map
                && let Some(crate::shapes::Shape::Closure { id: transform, .. }) =
                    self.shapes.get(inputs[2].ty)
                && self
                    .functions
                    .get(transform)
                    .is_some_and(|f| f.params.len() == args.len() - inputs.len() + 1)
            {
                let mut local = args.to_vec();
                local[2] = Sources::from([super::Source::Unknown]);
                Some(local)
            } else {
                None
            };
            #[cfg(feature = "independent")]
            let args = receiver_args.as_deref().unwrap_or(args);
            for ((source, site), &span) in &callee.receivers {
                let origins = self.instantiate(source, inputs, args);
                for origin in origins {
                    self.receivers.entry((origin, *site)).or_insert(span);
                }
            }
        }
        #[cfg(feature = "independent")]
        if let [roots, keys] = args
            && id.module == "Keyword"
            && self.functions.get(id).is_some_and(|f| f.native_helper)
        {
            match id.name.as_str() {
                "get_values" => {
                    if let Some(values) = super::Source::local_values(roots, keys) {
                        return values;
                    }
                    return super::Source::values(super::Source::matching_values(
                        roots, keys, false, self.paths,
                    ));
                }
                "delete" => {
                    let mut result = without(roots.clone(), keys);
                    super::Source::update_pairs(&mut result, keys, None, self.paths.max_list);
                    return result;
                }
                _ => (),
            }
        }
        if let [incoming, seed, ..] = args
            && collects_map
        {
            let projection =
                self.transform(&inputs[2..], &inputs[0], incoming, &args[inputs.len()..]);
            return self.collected(
                &inputs[0],
                projection,
                incoming.clone(),
                seed.clone(),
                layout,
            );
        }
        if let [roots, keys, fields] = args
            && self.functions.get(id).is_some_and(|f| f.native_keyword_put)
        {
            let rows = roots.clone();
            #[cfg(feature = "independent")]
            let rows = {
                let mut rows = rows;
                super::Source::update_pairs(
                    &mut rows,
                    keys,
                    Some((layout, fields)),
                    self.paths.max_list,
                );
                rows
            };
            return insert(rows, keys, fields.clone(), layout);
        }
        // The native fetch! helper returns the selected field or raises.
        // Its recursive list walk obscures the projection in its body.
        if let [roots, keys] = args
            && self
                .functions
                .get(id)
                .is_some_and(|f| f.native_keyword_fetch)
        {
            return lookup(roots, keys, self.paths);
        }
        // Both paths through Map.pop return a map without the
        // requested key, including the key-not-found branch.
        if let [roots, keys, defaults @ ..] = args
            && self.functions.get(id).is_some_and(|f| f.native_map_pop)
        {
            let mut found = lookup(roots, keys, self.paths);
            found.extend(defaults.iter().flatten().cloned());
            let mut result = pair(0, found);
            result.extend(pair(1, without(roots.clone(), keys)));
            return result;
        }
        #[cfg(feature = "independent")]
        if let Some(f) = self.functions.get(id)
            && let Some((cell, input)) = forwarded_default(&f.body)
            && self.traces_reads(cell)
            && let super::ExprKind::Variable(version) = input.kind
            && let Some(index) = f.params.iter().position(|(v, _)| *v == version)
            && let Some(default) = args.get(index)
        {
            self.record_default(cell, expr, default);
            return Sources::from([super::Source::Cell(
                cell,
                None,
                Vec::new(),
                Some(std::ptr::from_ref(expr)),
            )]);
        }
        // Attribute a direct getter's snapshot to its invocation. The
        // same getter can read different fields on either side of a write.
        #[cfg(feature = "independent")]
        if let Some(f) = self.functions.get(id)
            && let Some(cell) = snapshot_getter(&f.body)
            // The first visit may precede this getter's summary. A
            // missing list origin would expose an unreachable Enum.at
            // fallback that monotone summary growth could never remove.
            && let Some(roots) = self.snapshot_source(cell, expr)
        {
            return roots;
        }
        #[cfg(feature = "independent")]
        if self.writes.is_none()
            && self.paths.max_list > 0
            && inputs.is_empty()
            && callee.is_none_or(|f| f.returned.is_empty())
            && let Some(values) = self.fixed_forwarder(id)
        {
            return values;
        }
        #[cfg(feature = "independent")]
        if self.writes.is_none()
            && let [list] = args
            && self.rebuilds_list(id)
        {
            return list.clone();
        }
        #[cfg(feature = "independent")]
        let projection = std::cell::OnceCell::new();
        callee
            .into_iter()
            .flat_map(|summary| &summary.returned)
            .flat_map(|s| {
                #[cfg(feature = "independent")]
                let returned;
                #[cfg(feature = "independent")]
                let s = if let super::Source::Cell(cell, position, keys, Some(site)) = s
                    && self.traces_reads(*cell)
                    && *projection.get_or_init(|| self.projected_read(id)) == Some(*site)
                {
                    returned = super::Source::Cell(
                        *cell,
                        *position,
                        keys.clone(),
                        Some(std::ptr::from_ref(expr)),
                    );
                    &returned
                } else {
                    s
                };
                self.instantiate(s, inputs, args)
            })
            .collect()
    }
}

impl<'a> Trace<'a, '_> {
    pub(super) fn invoke(
        &mut self,
        id: &'a FunctionId,
        inputs: &'a [TypedExpr],
        expr: &'a TypedExpr,
        vars: &super::BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> Sources {
        #[cfg(feature = "independent")]
        use super::Source;
        let mut args: Vec<_> = inputs
            .iter()
            .map(|arg| self.visit(arg, vars, subjects))
            .collect();
        #[cfg(feature = "independent")]
        if self.is_concat(id) {
            match inputs {
                [left, right] => {
                    if let Some(rows) = self.append_positions(&args[0], &args[1]) {
                        return rows;
                    }
                    if self.writes.is_some() {
                        let b = args.pop().expect("right operand");
                        let a = args.pop().expect("left operand");
                        return self.join(&[(left, a), (right, b)]);
                    }
                }
                [_] if self.writes.is_some() => {
                    return Source::flatten(args.pop().expect("one visited operand"));
                }
                _ => (),
            }
        }
        if self.functions.get(id).is_some_and(|f| f.native_map_into)
            && let [_, _, transform] = inputs
            && let Some(closure) = self.literal(transform)
            && let Some(captures) = self.captures.get(&std::ptr::from_ref(closure))
        {
            args.extend_from_slice(captures);
        }
        let result = self.call(id, inputs, &args, expr);
        #[cfg(feature = "independent")]
        if !args.is_empty()
            && let Some(rows) = self.forwarded_append(id, &args)
        {
            return rows;
        }
        #[cfg(feature = "independent")]
        if id.module == "ExNative.Native.EnumFinite"
            && self
                .functions
                .get(id)
                .is_some_and(|f| f.native_helper && f.origin.name == "drop")
            && let [_, count] = inputs
        {
            return self.sliced(&args[0], count, false);
        }
        #[cfg(feature = "independent")]
        if let Some(values) = self.indexed(id, inputs, &args, expr, &result) {
            return values;
        }
        #[cfg(feature = "independent")]
        if self.writes.is_some()
            && self
                .functions
                .get(id)
                .is_some_and(|f| f.native_keyword_fetch)
            && let [input, key] = inputs
            && let Some(choices) = self.keyword_choice(input, key)
        {
            self.endpoints.insert(std::ptr::from_ref(expr), choices);
            return result;
        }
        // The summary already accounts for the helper's effects, including
        // evaluation of an explicit default. Only refine its returned value
        // when the caller proves which element the helper must return.
        #[cfg(feature = "independent")]
        if self.writes.is_some()
            && let Some(f) = self.functions.get(id)
            && let super::ExprKind::ListEndpoint { end, list, .. } = &f.body.kind
            && let super::ExprKind::Variable(version) = list.kind
            && let Some(index) = f.params.iter().position(|(v, _)| *v == version)
            && let Some(input) = inputs.get(index)
            && let Some((choices, false)) = self.endpoint_choices(input, *end, None)
        {
            self.endpoints.insert(std::ptr::from_ref(expr), choices);
            return Source::list_projection(&args[index], Some(*end), self.paths);
        }
        result
    }
}

impl<'a> Trace<'a, '_> {
    pub(super) fn instantiate(
        &mut self,
        source: &super::Source,
        inputs: &'a [TypedExpr],
        args: &[Sources],
    ) -> Sources {
        use super::super::sources::Operation;
        source.resolve_with(args, self.paths, &mut |operation| match operation {
            Operation::Collect(index, output, values) => self.overlay_argument(
                index.and_then(|i| inputs.get(i)),
                values,
                Sources::new(),
                output,
            ),
            #[cfg(feature = "independent")]
            Operation::Reply(reply) => {
                let target = super::delivery::Recipient::Parameter(reply.arg, reply.pid_field);
                let mut values = Sources::new();
                for recipient in self.recipient_argument(&target, inputs, args) {
                    values.extend(self.response(recipient, reply.response, reply.depth));
                }
                reply
                    .reply_fields
                    .into_iter()
                    .fold(values, |sources, index| super::field(index, &sources))
            }
        })
    }
}
