//! Resolve the effects of a call even when the returned container
//! has a more precise rule than the callee's generic return summary.
use super::{FunctionId, Sources, Trace, TypedExpr, insert, lookup, pair, without};
use crate::shapes::TypeKey;

impl<'a> Trace<'a, '_> {
    pub(super) fn call(
        &mut self,
        id: &FunctionId,
        inputs: &'a [TypedExpr],
        args: &[Sources],
        layout: TypeKey,
    ) -> Sources {
        self.dependencies.insert(id.clone());
        let callee = self.known.get(id);

        if let Some(callee) = callee {
            #[cfg(feature = "independent")]
            if self.writes.is_some() {
                for (cell, source) in &callee.writes {
                    let values = source.resolve_with(args, self.paths, &|index, output, values| {
                        self.overlay_argument(
                            index.and_then(|i| inputs.get(i)),
                            values,
                            Sources::new(),
                            output,
                        )
                    });
                    self.record(*cell, values);
                }
            }
            for (source, &span) in &callee.receivers {
                let origins = source.resolve_with(args, self.paths, &|index, output, values| {
                    self.overlay_argument(
                        index.and_then(|i| inputs.get(i)),
                        values,
                        Sources::new(),
                        output,
                    )
                });
                for origin in origins {
                    self.receivers.entry(origin).or_insert(span);
                }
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
        callee
            .into_iter()
            .flat_map(|summary| &summary.returned)
            .flat_map(|s| {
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
