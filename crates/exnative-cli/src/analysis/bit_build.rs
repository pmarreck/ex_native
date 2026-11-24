use super::{Analyzer, BitWidth, ExprKind, FunctionId, Type, TypedExpr};
use crate::diagnostic::Diagnostic;
use crate::wire::{BitOrder, BuildSegment, Expr, NumericBitSize};

pub struct BitPart {
    pub value: TypedExpr,
    pub width: BitWidth,
    pub kind: BitPartKind,
}

pub enum BitPartKind {
    Integer(BitOrder),
    Slice,
}

impl Analyzer<'_> {
    pub(super) fn bit_build(
        &mut self,
        segments: &[BuildSegment],
        caller: &FunctionId,
        scope: &[(u32, Type)],
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let mut remainder = Some(0usize);
        let mut parts = Vec::with_capacity(segments.len());
        for segment in segments {
            let (value, width, kind) = match segment {
                BuildSegment::Literal { value } => (
                    self.expression(value, caller, scope)?,
                    BitWidth::Remaining(1),
                    BitPartKind::Slice,
                ),
                BuildSegment::Integer { value, size, order } => {
                    let value = self.expression(value, caller, scope)?;
                    if value.ty != Type::Integer {
                        return Err(self.reject(
                            "EXN-TYPE-UNRESOLVED",
                            "integer bit construction requires an integer value",
                            &value.span,
                        ));
                    }
                    let width = match size {
                        NumericBitSize::Fixed { width } => BitWidth::Constant(*width),
                        NumericBitSize::Variable { value, unit } => {
                            self.build_width(value, *unit, caller, scope)?
                        }
                    };
                    (value, width, BitPartKind::Integer(*order))
                }
                BuildSegment::Slice { value, size, unit } => {
                    let value = self.expression(value, caller, scope)?;
                    if !self
                        .shapes
                        .alternatives(&value.ty)
                        .iter()
                        .all(|ty| ty.is_bit_sequence())
                    {
                        return Err(self.reject(
                            "EXN-TYPE-UNRESOLVED",
                            "bitstring construction requires a binary or bitstring value",
                            &value.span,
                        ));
                    }
                    let width = match size {
                        Some(size) => self.build_width(size, *unit, caller, scope)?,
                        None => BitWidth::Remaining(*unit),
                    };
                    (value, width, BitPartKind::Slice)
                }
                BuildSegment::Unsupported { span, description } => {
                    return Err(self.reject(
                        "EXN-UNSUPPORTED",
                        format!("{description} has no native lowering in this milestone"),
                        span,
                    ));
                }
            };
            let alignment = match &width {
                BitWidth::Constant(width) => Some(width % 8),
                BitWidth::Sized { unit, .. } => (unit % 8 == 0).then_some(0),
                BitWidth::Remaining(unit) if unit % 8 == 0 || value.ty == Type::Binary => Some(0),
                BitWidth::Remaining(_) => match &value.kind {
                    ExprKind::Bitstring { bits, .. } => Some(bits % 8),
                    _ => None,
                },
            };
            remainder = remainder
                .zip(alignment)
                .map(|(left, right)| (left + right) % 8);
            parts.push(BitPart { value, width, kind });
        }
        self.record_capability("bit-writer", "bitstring construction");
        self.record_capability("bit-segments", "bitstring construction");
        self.record_capability("bit-construction", "<<>>");
        let ty = match remainder {
            Some(0) => Type::Binary,
            Some(_) => Type::Bitstring,
            None => self.shapes.union([Type::Binary, Type::Bitstring]),
        };
        Ok((ty, ExprKind::BitBuild(parts)))
    }

    fn build_width(
        &mut self,
        size: &Expr,
        unit: usize,
        caller: &FunctionId,
        scope: &[(u32, Type)],
    ) -> Result<BitWidth, Diagnostic> {
        let size = self.expression(size, caller, scope)?;
        if size.ty != Type::Integer {
            return Err(self.reject(
                "EXN-TYPE-UNRESOLVED",
                "bitstring construction requires an integer size",
                &size.span,
            ));
        }
        if let ExprKind::Integer(value) = size.kind
            && let Some(width) = usize::try_from(value)
                .ok()
                .and_then(|value| value.checked_mul(unit))
        {
            return Ok(BitWidth::Constant(width));
        }
        Ok(BitWidth::Sized {
            value: Box::new(size),
            unit,
            bindings: Vec::new(),
        })
    }
}
