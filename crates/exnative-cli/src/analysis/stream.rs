use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::diagnostic::Diagnostic;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Map,
    Filter,
    Reject,
    Drop,
    DropWhile,
    Take,
    TakeWhile,
    WithIndex { default: bool },
}

impl Stage {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Map => "Stream.map/2",
            Self::Filter => "Stream.filter/2",
            Self::Reject => "Stream.reject/2",
            Self::Drop => "Stream.drop/2",
            Self::DropWhile => "Stream.drop_while/2",
            Self::Take => "exnative_bif.stream_take_forward/2",
            Self::TakeWhile => "Stream.take_while/2",
            Self::WithIndex { default: true } => "Stream.with_index/1",
            Self::WithIndex { default: false } => "Stream.with_index/2",
        }
    }

    fn tag(self) -> Option<&'static str> {
        match self {
            Self::Map => None,
            Self::Filter => Some("filter"),
            Self::Reject => Some("reject"),
            Self::Drop => Some("drop"),
            Self::DropWhile => Some("drop_while"),
            Self::Take => Some("take"),
            Self::TakeWhile => Some("take_while"),
            Self::WithIndex { .. } => Some("index"),
        }
    }
}

impl Analyzer<'_> {
    pub(super) fn stream_transform(
        &mut self,
        source: TypedExpr,
        transform: Option<TypedExpr>,
        stage: Stage,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let transform = transform.unwrap_or_else(|| {
            assert!(matches!(stage, Stage::WithIndex { default: true }));
            TypedExpr {
                id: format!("{}.stream.index", source.id),
                span: source.span.clone(),
                ty: Type::Integer,
                kind: ExprKind::Integer(0),
            }
        });
        let valid = self
            .shapes
            .alternatives(&transform.ty)
            .iter()
            .all(|&ty| match stage {
                Stage::Drop | Stage::Take => ty == Type::Integer,
                Stage::WithIndex { .. } => {
                    ty == Type::Integer || self.shapes.function_arity(ty) == Some(2)
                }
                _ => self.shapes.function_arity(ty) == Some(1),
            });
        if !valid {
            return Err(self.reject(
                "EXN-TYPE",
                format!("{} received an unsupported argument layout", stage.label()),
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
        let items = stage
            .tag()
            .map(atom)
            .into_iter()
            .chain([transform])
            .collect::<Vec<_>>();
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
