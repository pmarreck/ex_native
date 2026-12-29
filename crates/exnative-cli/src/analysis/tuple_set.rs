use super::{Analyzer, ExprKind, Shape, Type, TypedExpr};
use crate::analysis::Capability;

pub struct DynamicTupleSet {
    pub index: Box<TypedExpr>,
    pub tuple: Box<TypedExpr>,
    pub value: Box<TypedExpr>,
    pub layouts: Vec<(Type, Type)>,
    pub fixed_position: Option<usize>,
    pub zero_based: bool,
}

impl Analyzer<'_> {
    pub(super) fn set_tuple_element(
        &mut self,
        index: TypedExpr,
        tuple: TypedExpr,
        value: TypedExpr,
        zero_based: bool,
    ) -> (Type, ExprKind) {
        let first_index = i64::from(!zero_based);
        let fixed = match index.kind {
            ExprKind::Integer(position) if position >= first_index => {
                usize::try_from(position - first_index).ok()
            }
            _ => None,
        };
        if let Some(position) = fixed
            && let Some(Shape::Tuple(fields)) = self.shapes.get(tuple.ty)
            && position < fields.len()
        {
            let mut fields = fields.clone();
            fields[position] = value.ty;
            return (
                self.shapes.tuple(fields),
                ExprKind::TupleSet {
                    tuple: Box::new(tuple),
                    index: position,
                    value: Box::new(value),
                },
            );
        }
        let literal = matches!(index.kind, ExprKind::Integer(_) | ExprKind::LargeInteger(_));
        let numeric = self
            .shapes
            .alternatives(&index.ty)
            .iter()
            .any(|ty| ty.is_integer());
        let mut layouts = Vec::new();
        if numeric && (!literal || fixed.is_some()) {
            for input in self.shapes.alternatives(&tuple.ty).to_vec() {
                let Some(Shape::Tuple(fields)) = self.shapes.get(input) else {
                    continue;
                };
                if fields.is_empty() || fixed.is_some_and(|position| position >= fields.len()) {
                    continue;
                }
                let mut output = fields.clone();
                if let Some(position) = fixed {
                    output[position] = value.ty;
                } else {
                    for field in &mut output {
                        *field = self.shapes.union([*field, value.ty]);
                    }
                }
                let output = self.shapes.tuple(output);
                layouts.push((input, output));
            }
        }
        let result = if layouts.is_empty() {
            Type::ATOM
        } else {
            self.shapes.union(layouts.iter().map(|(_, output)| *output))
        };
        self.record_capability(Capability::DYNAMIC_TUPLE_SET, "erlang.setelement/3");
        (
            result,
            ExprKind::DynamicTupleSet(DynamicTupleSet {
                index: Box::new(index),
                tuple: Box::new(tuple),
                value: Box::new(value),
                layouts,
                fixed_position: fixed,
                zero_based,
            }),
        )
    }
}
