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

impl<'a> Trace<'a, '_> {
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

        if let Some(callee) = callee {
            #[cfg(feature = "independent")]
            if self.writes.is_some() {
                for (cell, source, site) in &callee.writes {
                    let values = source.resolve_with(args, self.paths, &|index, output, values| {
                        self.overlay_argument(
                            index.and_then(|i| inputs.get(i)),
                            values,
                            Sources::new(),
                            output,
                        )
                    });
                    let mut site = *site;
                    if self
                        .functions
                        .get(id)
                        .is_some_and(|f| std::ptr::eq(&f.body, site.store))
                    {
                        site.caller = Some(std::ptr::from_ref(expr));
                    }
                    self.record(*cell, site, values);
                }
            }
            for ((source, site), &span) in &callee.receivers {
                let origins = source.resolve_with(args, self.paths, &|index, output, values| {
                    self.overlay_argument(
                        index.and_then(|i| inputs.get(i)),
                        values,
                        Sources::new(),
                        output,
                    )
                });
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
                    return super::Source::values(super::Source::matching_values(
                        roots, keys, false, self.paths,
                    ));
                }
                "delete" => return without(roots.clone(), keys),
                _ => (),
            }
        }
        if let [incoming, seed, ..] = args
            && self.functions.get(id).is_some_and(|f| f.native_map_into)
            && !self.shapes.alternatives(&inputs[1].ty).is_empty()
            && self
                .shapes
                .alternatives(&inputs[1].ty)
                .iter()
                .all(|&ty| matches!(self.shapes.get(ty), Some(crate::shapes::Shape::Map(..))))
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
            return insert(roots.clone(), keys, fields.clone(), layout);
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
        // Attribute a direct getter's snapshot to its invocation. The
        // same getter can read different fields on either side of a write.
        #[cfg(feature = "independent")]
        if self.writes.is_some()
            && let Some(f) = self.functions.get(id)
            && let Some(cell) = direct_getter(&f.body)
        {
            return Sources::from([super::Source::Cell(
                cell,
                None,
                Vec::new(),
                Some(std::ptr::from_ref(expr)),
            )]);
        }
        #[cfg(feature = "independent")]
        let projection = self.writes.as_ref().and_then(|_| self.projected_read(id));
        callee
            .into_iter()
            .flat_map(|summary| &summary.returned)
            .flat_map(|s| {
                #[cfg(feature = "independent")]
                let returned;
                #[cfg(feature = "independent")]
                let s = if let super::Source::Cell(cell, position, keys, Some(site)) = s
                    && projection == Some(*site)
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
                s.resolve_with(args, self.paths, &|index, output, values| {
                    self.overlay_argument(
                        index.and_then(|i| inputs.get(i)),
                        values,
                        Sources::new(),
                        output,
                    )
                })
            })
            .collect()
    }
}
