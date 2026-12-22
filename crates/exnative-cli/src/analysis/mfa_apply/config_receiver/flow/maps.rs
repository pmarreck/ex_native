//! Evaluate each operand before discarding a shadowed field. The write
//! analysis can identify equal bound keys even when the shape cannot.
use super::{BTreeMap, Sources, Trace, TypedExpr, insert};
#[cfg(feature = "independent")]
use super::{Source, map_fields};

impl<'a> Trace<'a, '_> {
    pub(super) fn map_literal(
        &mut self,
        expr: &'a TypedExpr,
        entries: &'a [(TypedExpr, TypedExpr)],
        vars: &BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> Sources {
        let mut roots = Sources::new();
        let mut fields_written = Vec::new();
        for (key, value) in entries {
            let keys = self.visit(key, vars, subjects);
            let fields = self.visit(value, vars, subjects);
            if self
                .shapes
                .alternatives(&key.ty)
                .iter()
                .any(|k| k.is_atom())
            {
                roots = insert(roots, &keys, fields.clone(), expr.ty.canonical_key());
                fields_written.push((keys, fields));
            }
        }
        self.entries
            .insert(std::ptr::from_ref(expr), fields_written);
        roots
    }

    pub(super) fn map_put(
        &mut self,
        expr: &'a TypedExpr,
        (map, key, value): (&'a TypedExpr, &'a TypedExpr, &'a TypedExpr),
        vars: &BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> Sources {
        let roots = self.visit(map, vars, subjects);
        let keys = self.visit(key, vars, subjects);
        let fields = self.visit(value, vars, subjects);
        // Numeric stores replace an earlier atom even though
        // the new value itself cannot name a module.
        #[cfg(feature = "independent")]
        let fields = if self.writes.is_some()
            && self.shapes.singleton_atom(key.ty).is_some()
            && (value.ty.is_integer() || value.ty.is_float())
        {
            Sources::from([Source::Stored(value.ty.canonical_key(), None)])
        } else {
            fields
        };
        if self
            .shapes
            .alternatives(&key.ty)
            .iter()
            .any(|k| k.is_atom())
        {
            #[cfg(feature = "independent")]
            if self.writes.is_some() {
                self.map_fields.insert(
                    std::ptr::from_ref(expr),
                    map_fields::Entry::new(key, value, &keys, &fields, &self.key_aliases),
                );
            }
            insert(roots, &keys, fields, expr.ty.canonical_key())
        } else {
            roots
        }
    }

    pub(super) fn merge_maps(
        &mut self,
        expr: &'a TypedExpr,
        operands: &'a [TypedExpr],
        vars: &BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> Sources {
        let seed = self.visit(&operands[0], vars, subjects);
        let incoming = self.visit(&operands[1], vars, subjects);
        self.overlay(&operands[1], incoming, seed, expr.ty.canonical_key())
    }
}
