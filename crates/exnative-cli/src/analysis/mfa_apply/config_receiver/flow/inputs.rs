//! Resolve bound inputs and attach source locations to atom writes
//! before a projection or a helper call can lose them.
#[cfg(feature = "independent")]
use super::Source;
use super::{ExprKind, Sources, Trace, TypedExpr};
use std::collections::BTreeMap;

impl<'a> Trace<'a, '_> {
    pub(super) fn literal(&self, expr: &'a TypedExpr) -> Option<&'a TypedExpr> {
        match &expr.kind {
            ExprKind::Map(_) | ExprKind::List { .. } => Some(expr),
            #[cfg(feature = "independent")]
            ExprKind::MapPut { .. } | ExprKind::EnvRead { .. } => Some(expr),
            #[cfg(feature = "independent")]
            ExprKind::Call(id, _)
                if self.functions.get(id).is_some_and(|f| f.native_keyword_put) =>
            {
                Some(expr)
            }
            ExprKind::Case { .. }
                if super::super::variants::environments(self.shapes, expr).is_some() =>
            {
                Some(expr)
            }
            ExprKind::Variable(version) => self.literals.get(version).copied(),
            ExprKind::Tuple(_) if self.captures.contains_key(&std::ptr::from_ref(expr)) => {
                Some(expr)
            }
            _ => None,
        }
    }

    pub(super) fn visit(
        &mut self,
        expr: &'a TypedExpr,
        vars: &BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> Sources {
        let result = self.trace(expr, vars, subjects);
        #[cfg(feature = "independent")]
        if self.writes.is_some() && expr.ty.is_atom() {
            return result
                .into_iter()
                .map(|v| match v {
                    Source::Literal(name) => Source::Stored(
                        expr.ty.canonical_key(),
                        Some(Box::new(crate::analysis::app_env::WrittenAtom {
                            map_default: None,
                            name,
                            file: expr.span.file.clone(),
                            line: expr.span.line as usize,
                            column: expr.span.column as usize,
                        })),
                    ),
                    Source::Unknown => Source::Stored(expr.ty.canonical_key(), None),
                    other => other.atom_projection(expr.ty.canonical_key()),
                })
                .collect();
        }
        result
    }
}
