use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::analysis::Capability;
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shape;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Map,
    Key,
    Callback,
    Fallback,
    Previous,
}

impl Input {
    pub fn name(self) -> &'static str {
        match self {
            Self::Map => "_update_map",
            Self::Key => "_update_key",
            Self::Callback => "_update_callback",
            Self::Fallback => "_update_fallback",
            Self::Previous => "_update_previous",
        }
    }
}

impl Analyzer<'_> {
    pub(super) fn map_update_same_layout(
        &mut self,
        args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let mut args = args;
        let fallback = args.pop().expect("resolved map update fallback");
        let id = format!("{}.update", args[0].id);
        let Some(Shape::Map(Some((Type::Atom(_), value)), _)) = self.shapes.get(args[0].ty) else {
            return self.invoke_values(&id, span, fallback, args);
        };
        if !args[1].ty.is_atom() || matches!(self.shapes.get(*value), Some(Shape::Union(_))) {
            return self.invoke_values(&id, span, fallback, args);
        }
        let value = *value;
        let project = |ty, input: Input| TypedExpr {
            id: format!("{id}.{}", input.name()),
            span: span.clone(),
            ty,
            kind: ExprKind::MapUpdateInput(input),
        };
        let (updated, kind) = self.invoke_values(
            &format!("{id}.update"),
            span,
            project(args[2].ty, Input::Callback),
            vec![project(value, Input::Previous)],
        )?;
        if !self.shapes.same_repr(updated, value) {
            return self.invoke_values(&id, span, fallback, args);
        }
        let update = TypedExpr {
            id: format!("{id}.updated"),
            span: span.clone(),
            ty: updated,
            kind,
        };
        let (result, kind) = self.invoke_values(
            &format!("{id}.missing"),
            span,
            project(fallback.ty, Input::Fallback),
            vec![
                project(args[0].ty, Input::Map),
                project(args[1].ty, Input::Key),
                project(args[2].ty, Input::Callback),
            ],
        )?;
        if !matches!(self.shapes.get(result), Some(Shape::Map(Some((Type::Atom(_), result_value)), _)) if self.shapes.same_repr(*result_value, value))
        {
            return self.invoke_values(&id, span, fallback, args);
        }
        let missing = TypedExpr {
            id: format!("{id}.fallback"),
            span: span.clone(),
            ty: result,
            kind,
        };
        let arguments = Box::new([args.remove(0), args.remove(0), args.remove(0), fallback]);
        Ok((
            result,
            ExprKind::MapUpdateSame {
                arguments,
                update: Box::new(update),
                missing: Box::new(missing),
                path_len: 0,
            },
        ))
    }

    pub(super) fn map_path_update(
        &mut self,
        args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let Ok([map, path, callback, fallback]): Result<[TypedExpr; 4], _> = args.try_into() else {
            unreachable!("resolved nested map update arity");
        };
        let id = format!("{}.map_path", map.id);
        let ExprKind::Tuple(keys) = &path.kind else {
            return Err(self.reject(
                "EXN-TYPE",
                "native map update paths need literal atom keys",
                span,
            ));
        };
        if keys.len() < 2 || !keys.iter().all(|key| matches!(key.kind, ExprKind::Atom(_))) {
            return Err(self.reject(
                "EXN-TYPE",
                "native map update paths need at least two literal atom keys",
                span,
            ));
        }
        let path_len = keys.len();
        let lookup = |analyzer: &Self, ty| match analyzer.shapes.get(ty) {
            Some(Shape::Map(Some((Type::Atom(_), value)), _)) => Some(*value),
            _ => None,
        };
        let leaf = (0..path_len).try_fold(map.ty, |ty, _| lookup(self, ty));
        let canonical = self
            .definitions
            .get(&super::FunctionId::new("Map", "update!", 3))
            .is_some_and(|function| {
                function.native_frame_file.as_deref() == Some("frontend/stdlib/map.ex")
            });
        let Some(leaf) = leaf
            .filter(|&leaf| canonical && !matches!(self.shapes.get(leaf), Some(Shape::Union(_))))
        else {
            return self.invoke_values(&id, span, fallback, vec![map, callback]);
        };
        let project = |ty, input: Input| TypedExpr {
            id: format!("{id}.{}", input.name()),
            span: span.clone(),
            ty,
            kind: ExprKind::MapUpdateInput(input),
        };
        let (updated, kind) = self.invoke_values(
            &format!("{id}.leaf"),
            span,
            project(callback.ty, Input::Callback),
            vec![project(leaf, Input::Previous)],
        )?;
        if !self.shapes.same_repr(updated, leaf) {
            return self.invoke_values(&id, span, fallback, vec![map, callback]);
        }
        let update = TypedExpr {
            id: format!("{id}.updated"),
            span: span.clone(),
            ty: updated,
            kind,
        };
        let (result, kind) = self.invoke_values(
            &format!("{id}.missing"),
            span,
            project(fallback.ty, Input::Fallback),
            vec![
                project(map.ty, Input::Map),
                project(callback.ty, Input::Callback),
            ],
        )?;
        if lookup(self, result).map(|ty| self.shapes.repr(ty))
            != lookup(self, map.ty).map(|ty| self.shapes.repr(ty))
        {
            return self.invoke_values(&id, span, fallback, vec![map, callback]);
        }
        let missing = TypedExpr {
            id: format!("{id}.fallback"),
            span: span.clone(),
            ty: result,
            kind,
        };
        self.record_capability(
            Capability::NESTED_MAP_UPDATE,
            "one mutable descent through a typed map path",
        );
        Ok((
            result,
            ExprKind::MapUpdateSame {
                arguments: Box::new([map, path, callback, fallback]),
                update: Box::new(update),
                missing: Box::new(missing),
                path_len,
            },
        ))
    }
}
