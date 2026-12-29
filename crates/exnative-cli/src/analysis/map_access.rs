use super::{Adapter, Analyzer, ExprKind, Type, TypedExpr};
use crate::analysis::Capability;
use crate::diagnostic::Diagnostic;
use crate::type_predicate::TypePredicate;

impl Analyzer<'_> {
    pub(super) fn lower_map_fetch(
        &mut self,
        mut args: impl Iterator<Item = TypedExpr>,
        key_first: bool,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let first = args.next().expect("resolved map fetch arity");
        let second = args.next().expect("resolved map fetch arity");
        let (map, key) = if key_first {
            (second, first)
        } else {
            (first, second)
        };
        let entries = self.map_members(&map)?;
        self.require_map_key(key.ty, "map lookup keys", &key.span)?;
        let values: Vec<_> = entries
            .into_iter()
            .flatten()
            .filter(|(domain, _)| self.shapes.map_key_layouts_overlap(*domain, key.ty))
            .map(|(_, value)| value)
            .collect();
        let hit = (!values.is_empty()).then(|| {
            let value = self.shapes.union(values);
            self.shapes.tuple(vec![Type::ATOM, value])
        });
        let ty = self.shapes.union(hit.into_iter().chain([Type::ATOM]));
        Ok((
            ty,
            ExprKind::MapFetch {
                map: Box::new(map),
                key: Box::new(key),
                hit,
                key_first,
            },
        ))
    }

    pub(super) fn lower_map_put(
        &mut self,
        mut args: impl Iterator<Item = TypedExpr>,
        map_first: bool,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let first = args.next().expect("resolved map insert arity");
        let second = args.next().expect("resolved map insert arity");
        let third = args.next().expect("resolved map insert arity");
        let (map, key, value) = if map_first {
            (first, second, third)
        } else {
            (third, first, second)
        };
        self.map_insert(map, key, value, map_first, false)
    }

    pub(super) fn lower_map_size(
        &mut self,
        value: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let alternatives = self.shapes.alternatives(&value.ty);
        let is_map = |ty| TypePredicate::Map.result_for(ty, &self.shapes) == Some(true);
        // Even when every alternative is a non-map, map_size/1 is a
        // valid call. Its BadMapError is observable by callers and monitors.
        let rejected: Vec<_> = alternatives
            .iter()
            .copied()
            .filter(|&ty| !is_map(ty))
            .collect();
        let bad_map = if rejected.is_empty() {
            None
        } else {
            self.record_capability(Capability::MAP_SIZE_TYPE_CHECK, Adapter::MapSize.name());
            Some(self.shapes.union(rejected))
        };
        let actor_arguments = bad_map
            .filter(|&term| self.retains_arguments() && self.shapes.is_sendable(term))
            .map(|term| self.shapes.list(Some(term)));
        Ok((
            Type::Integer,
            ExprKind::MapSize {
                value: Box::new(value),
                bad_map,
                actor_arguments,
            },
        ))
    }
}
