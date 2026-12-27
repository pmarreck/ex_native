use super::{
    Adapter, Analyzer, ExprKind, Iteration, ListOperation, ListPredicate, Type, TypedExpr,
};
use crate::diagnostic::Diagnostic;
use crate::shapes::Shape;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Map,
    Each,
    Dedup,
    DedupBy,
    Delegated,
    Uniq,
    UniqBy,
    Filter,
    Reject,
    Drop,
    DropEvery,
    DropWhile,
    MapEvery,
    Scan { initial: bool },
    Take,
    TakeEvery,
    TakeWhile,
    WithIndex { default: bool },
}

impl Stage {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Map => "Stream.map/2",
            Self::Each => "Stream.each/2",
            Self::Dedup => "Stream.dedup/1",
            Self::DedupBy => "Stream.dedup_by/2",
            Self::Delegated => "exnative_bif.stream_delegated/1",
            Self::Uniq => "Stream.uniq/1",
            Self::UniqBy => "Stream.uniq_by/2",
            Self::Filter => "Stream.filter/2",
            Self::Reject => "Stream.reject/2",
            Self::Drop => "Stream.drop/2",
            Self::DropEvery => "Stream.drop_every/2",
            Self::DropWhile => "Stream.drop_while/2",
            Self::MapEvery => "Stream.map_every/3",
            Self::Scan { initial: false } => "Stream.scan/2",
            Self::Scan { initial: true } => "Stream.scan/3",
            Self::Take => "exnative_bif.stream_take_forward/2",
            Self::TakeEvery => "Stream.take_every/2",
            Self::TakeWhile => "Stream.take_while/2",
            Self::WithIndex { default: true } => "Stream.with_index/1",
            Self::WithIndex { default: false } => "Stream.with_index/2",
        }
    }

    fn tag(self) -> Option<&'static str> {
        match self {
            Self::Map => None,
            Self::Each => Some("each"),
            Self::Dedup | Self::DedupBy => Some("dedup"),
            Self::Delegated => Some("delegated"),
            Self::Uniq | Self::UniqBy => Some("uniq"),
            Self::Filter => Some("filter"),
            Self::Reject => Some("reject"),
            Self::Drop => Some("drop"),
            Self::DropEvery => Some("drop_every"),
            Self::DropWhile => Some("drop_while"),
            Self::MapEvery => Some("map_every"),
            Self::Scan { .. } => Some("scan"),
            Self::Take => Some("take"),
            Self::TakeEvery => Some("take_every"),
            Self::TakeWhile => Some("take_while"),
            Self::WithIndex { .. } => Some("index"),
        }
    }
}

/// The function of `ExNative.Native.EnumFinite` that takes the items of a
/// stream one at a time. The compiler writes a loop for the other sources.
pub(super) fn consumer(adapter: Adapter) -> Option<&'static str> {
    Some(match adapter {
        Adapter::EnumReduce => "reduce",
        Adapter::Iterate(Iteration::EnumMap) => "map",
        Adapter::Iterate(Iteration::EnumEach) => "each",
        Adapter::ListSequence(ListOperation::Sum) => "sum",
        Adapter::Iterate(Iteration::EnumFilter) => "filter",
        Adapter::Iterate(Iteration::EnumFlatMap) => "flat_map",
        Adapter::ListPredicate(ListPredicate::SplitWith) => "split_with",
        Adapter::ListPredicate(ListPredicate::FindIndex) => "find_index",
        Adapter::ListDedup => "dedup",
        Adapter::ListSequence(ListOperation::Uniq) => "uniq",
        Adapter::ListSequence(ListOperation::Reverse) => "reverse",
        Adapter::Join { .. } => "join",
        Adapter::Iterate(Iteration::EnumMapJoin) => "map_join",
        Adapter::Iterate(Iteration::MapNew) => "map_new",
        _ => return None,
    })
}

impl Analyzer<'_> {
    /// Whether some value of this type came from a function of `Stream`: a
    /// `%Stream{}` or a function, which only `Enumerable.reduce/3` reads.
    pub(super) fn may_be_stream(&self, ty: Type) -> bool {
        let mut alternatives = self.shapes.alternatives(&ty).iter();
        alternatives.any(|&ty| match self.shapes.get(ty) {
            Some(Shape::Struct { module, .. }) => module == "Elixir.Stream",
            Some(
                Shape::StreamIterate { .. }
                | Shape::StreamUnfold { .. }
                | Shape::StreamResource { .. },
            ) => true,
            Some(Shape::Function { id, .. } | Shape::Closure { id, .. }) => {
                self.shapes.function_arity(ty) == Some(2)
                    && self
                        .definitions
                        .get(id)
                        .is_some_and(|function| function.native_helper)
            }
            _ => false,
        })
    }

    /// Elixir takes any function of two arguments as an enumerable. The
    /// helper that could read it is there only if the program calls `Stream`,
    /// and the answer must not depend on that.
    pub(super) fn reject_own_enumerable(
        &mut self,
        adapter: Adapter,
        source: &TypedExpr,
    ) -> Result<(), Diagnostic> {
        let mut alternatives = self.shapes.alternatives(&source.ty).iter();
        if alternatives.any(|&ty| self.shapes.function_arity(ty) == Some(2)) {
            return Err(self.reject(
                "EXN-UNSUPPORTED",
                format!(
                    "{} takes a function as its enumerable only if Stream made it; Stream.map(source, fn item -> item end) makes a stream of it",
                    adapter.name()
                ),
                &source.span,
            ));
        }
        Ok(())
    }

    pub(super) fn stream_transform(
        &mut self,
        source: TypedExpr,
        mut parameters: Vec<TypedExpr>,
        stage: Stage,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if matches!(stage, Stage::WithIndex { default: true }) {
            parameters.push(TypedExpr {
                id: format!("{}.stream.index", source.id),
                span: source.span.clone(),
                ty: Type::Integer,
                kind: ExprKind::Integer(0),
            });
        }
        for (index, parameter) in parameters.iter().enumerate() {
            let valid = self.shapes.alternatives(&parameter.ty).iter().all(|&ty| {
                let function = self.shapes.function_arity(ty);
                match (stage, index) {
                    (Stage::Drop | Stage::DropEvery | Stage::Take | Stage::TakeEvery, _)
                    | (Stage::MapEvery, 0) => ty.is_integer(),
                    (Stage::WithIndex { .. }, _) => ty.is_integer() || function == Some(2),
                    (Stage::Scan { initial: true }, 0) => true,
                    (Stage::Scan { .. }, _) => function == Some(2),
                    _ => function == Some(1),
                }
            });
            if !valid {
                return Err(self.reject(
                    "EXN-TYPE",
                    format!("{} received an unsupported argument layout", stage.label()),
                    &parameter.span,
                ));
            }
        }
        let mut atom = |label: &str| TypedExpr {
            id: format!("{}.stream.{label}", source.id),
            span: source.span.clone(),
            ty: self.shapes.atom(label),
            kind: ExprKind::Atom(label.into()),
        };
        let done = atom("nil");
        let tag = stage.tag();
        let items = tag
            .map(atom)
            .into_iter()
            .chain(parameters)
            .collect::<Vec<_>>();
        let fields = items.iter().map(|item| item.ty).collect();
        let layout = match tag {
            Some(tag) => self.shapes.tagged_tuple(fields, tag),
            None => self.shapes.tuple(fields),
        };
        let stage = TypedExpr {
            id: format!("{}.stream.stage", source.id),
            span: source.span.clone(),
            ty: layout,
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
