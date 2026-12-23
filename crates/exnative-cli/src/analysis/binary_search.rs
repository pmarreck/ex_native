use super::{Analyzer, ExprKind, Type, TypedExpr};

pub struct BinaryFirstMatchCall {
    pub args: [TypedExpr; 4],
    pub match_tuple: Type,
}

impl Analyzer<'_> {
    pub(super) fn binary_first_match(&mut self, args: Vec<TypedExpr>) -> (Type, ExprKind) {
        let args: [TypedExpr; 4] = args
            .try_into()
            .ok()
            .expect("resolved binary_first_match/4 arity");
        let match_tuple = self.shapes.tuple(vec![Type::Integer, Type::Integer]);
        let result = self.shapes.union([Type::ATOM, match_tuple]);
        (
            result,
            ExprKind::BinaryFirstMatch(Box::new(BinaryFirstMatchCall { args, match_tuple })),
        )
    }
}
