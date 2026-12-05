use super::{Analyzer, ExprKind, Type, TypedExpr};

pub struct WildcardCall {
    pub arguments: Box<[TypedExpr; 2]>,
    pub names: Type,
    pub pattern_error: Type,
    pub token: Type,
}

impl Analyzer<'_> {
    pub(super) fn wildcard_files(
        &mut self,
        pattern: TypedExpr,
        directory: TypedExpr,
    ) -> (Type, ExprKind) {
        self.record_capability("typed-list", "filelib.wildcard");
        let charlist = self.shapes.list(Some(Type::Integer));
        let names = self.shapes.list(Some(charlist));
        let ok = self.shapes.tagged_tuple(vec![Type::Atom, names], "ok");

        let token = self.shapes.union([Type::Integer, Type::Atom]);
        let tokens = self.shapes.list(Some(token));
        let arms = self.shapes.list(Some(tokens));
        let pattern_error = self
            .shapes
            .tagged_tuple(vec![Type::Atom, tokens, arms], "nested");
        let result = self.shapes.union([Type::Atom, ok, pattern_error]);

        (
            result,
            ExprKind::WildcardFiles(WildcardCall {
                arguments: Box::new([pattern, directory]),
                names: ok,
                pattern_error,
                token,
            }),
        )
    }
}
