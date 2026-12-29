//! A map collector accepts different pair layouts. Every alternative
//! must still have an admissible key, including ones hidden in a union.
use super::{
    Analyzer, Diagnostic, ExprKind, ForCollection, ForDomain, Shape, Span, Type, TypedExpr,
};
use crate::analysis::Capability;

impl Analyzer<'_> {
    pub(in crate::analysis) fn map_from_list(
        &mut self,
        list: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let Some((domain, element)) = self.list_domain(list.ty) else {
            return Err(self.reject(
                "EXN-TYPE",
                "maps.from_list/1 requires a proper list",
                &list.span,
            ));
        };
        let span = list.span.clone();
        let id = list.id.clone();
        let local = |suffix: &str, ty, kind| TypedExpr {
            id: format!("{id}.{suffix}"),
            span: span.clone(),
            ty,
            kind,
        };
        let Some(element) = element else {
            let ty = self.shapes.map(None);
            let empty = local("empty-map", ty, ExprKind::Map(Vec::new()));
            return Ok((ty, ExprKind::Block(vec![list, empty])));
        };
        let (ty, collection) = self.map_collection(Vec::new(), true, element, &span)?;
        let item = local(
            "pair",
            element,
            ExprKind::ForItem {
                bit_frame: false,
                preserve: false,
            },
        );
        let body = local(
            "yield",
            Type::ATOM,
            ExprKind::ForYield {
                value: Box::new(item),
                unique: false,
            },
        );
        let body = local(
            "map-pairs",
            Type::ATOM,
            ExprKind::ForLoop {
                source: Box::new(list),
                domain: ForDomain::List(domain),
                body: Box::new(body),
            },
        );
        self.record_capability(Capability::FOR_LIST, "maps.from_list/1");
        Ok((
            ty,
            ExprKind::ForCollect {
                body: Box::new(body),
                seed: None,
                element: Some(element),
                collection,
                unique: false,
            },
        ))
    }

    pub(super) fn map_collection(
        &mut self,
        seed_entries: Vec<Option<(Type, Type)>>,
        mut plain: bool,
        element: Type,
        span: &Span,
    ) -> Result<(Type, ForCollection), Diagnostic> {
        // Validate every alternative before joining the key and value
        // domains. A list of different pair types still builds one map.
        let mut keys = Vec::new();
        let mut values = Vec::new();
        // Keep the pair types in variant order. Code generation uses
        // exactly the projections validated here, including empty seeds.
        let mut items = Vec::new();
        for &member in self.shapes.alternatives(&element) {
            if let Some(Shape::Tuple(fields)) = self.shapes.get(member)
                && let [key, value] = fields.as_slice()
                && self.shapes.is_map_key(*key)
            {
                // Keep a key restriction attached to its own value. The
                // joined storage alone loses the original tuple tags.
                if self
                    .shapes
                    .may_have_tuple_tag(element, member, "__struct__")
                    && self
                        .shapes
                        .alternatives(key)
                        .iter()
                        .any(|k| k.is_atom() && self.shapes.can_be_atom(*k, "__struct__"))
                    && self.shapes.alternatives(value).iter().any(|v| v.is_atom())
                {
                    plain = false;
                }
                items.push((*key, *value));
                keys.push(*key);
                values.push(*value);
            } else {
                return Err(self.reject(
                    "EXN-TYPE-UNRESOLVED",
                    "map collector requires a key-value pair with a scalar or fixed-layout tuple key",
                    span,
                ));
            }
        }
        for &(key, value) in seed_entries.iter().flatten() {
            keys.push(key);
            values.push(value);
        }
        let key = self.shapes.union(keys);
        let value = self.shapes.union(values);
        let map = self.shapes.map(Some((key, value)));
        // A helper parameter widens literal atoms. Keep the no-struct
        // proof if it would otherwise disappear across that boundary.
        let parameter = self.shapes.parameter(map);
        let map = if plain && !self.shapes.excludes_struct_tag(parameter) {
            self.shapes.plain_map(map)
        } else {
            map
        };
        Ok((
            map,
            ForCollection::Map {
                key,
                value,
                seed_entries,
                items,
            },
        ))
    }
}
