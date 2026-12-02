use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::diagnostic::Diagnostic;

impl Analyzer<'_> {
    pub(super) fn stream_transform(
        &mut self,
        source: TypedExpr,
        transform: TypedExpr,
        filter: bool,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if self.shapes.function_arity(transform.ty) != Some(1) {
            return Err(self.reject(
                "EXN-TYPE",
                "stream transform requires a function of arity 1",
                &transform.span,
            ));
        }
        let atom = |label: &str| TypedExpr {
            id: format!("{}.stream.{label}", source.id),
            span: source.span.clone(),
            ty: Type::Atom,
            kind: ExprKind::Atom(label.into()),
        };
        let done = atom("nil");
        let items = if filter {
            vec![atom("filter"), transform]
        } else {
            vec![transform]
        };
        let stage = TypedExpr {
            id: format!("{}.stream.stage", source.id),
            span: source.span.clone(),
            ty: self
                .shapes
                .tuple(items.iter().map(|item| item.ty).collect()),
            kind: ExprKind::Tuple(items),
        };
        let funs = TypedExpr {
            id: format!("{}.stream.funs", source.id),
            span: source.span.clone(),
            ty: self.shapes.list(Some(stage.ty)),
            kind: ExprKind::List {
                items: vec![stage],
                tail: None,
            },
        };
        let fields = [("done", done.ty), ("enum", source.ty), ("funs", funs.ty)];
        let declaration = fields
            .iter()
            .map(|(name, _)| (*name).to_owned())
            .collect::<Vec<_>>();
        let ty = self.shapes.struct_type(
            "Elixir.Stream".into(),
            fields
                .into_iter()
                .map(|(name, ty)| (name.into(), ty))
                .collect(),
            &declaration,
        );
        Ok((
            ty,
            ExprKind::Struct(vec![(1, source), (2, funs), (0, done)]),
        ))
    }
}
