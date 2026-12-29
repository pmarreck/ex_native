use super::{Analyzer, BitWidth, ExprKind, FunctionId, Type, TypedExpr};
use crate::analysis::Capability;
use crate::diagnostic::Diagnostic;
use crate::wire::{BitEncoding, BitOrder, BuildSegment, Expr, NumericBitSize};

pub struct BitPart {
    pub value: TypedExpr,
    pub kind: BitPartKind,
}

pub enum BitPartKind {
    Integer(BitWidth, BitOrder),
    Float(BitWidth, BitOrder),
    Slice(BitWidth),
    Unicode(BitEncoding, BitOrder),
}

impl BitPart {
    /// Whether the value or its size can be wrong. The width of a constant
    /// or whole binary is right by its type.
    pub fn may_fail(&self) -> bool {
        match &self.kind {
            BitPartKind::Integer(width, _) => {
                !self.value.ty.is_integer() || matches!(width, BitWidth::Sized { .. })
            }
            BitPartKind::Slice(BitWidth::Remaining(1)) => !self.value.ty.is_bit_sequence(),
            BitPartKind::Slice(BitWidth::Remaining(8)) => !self.value.ty.is_binary(),
            BitPartKind::Slice(_) | BitPartKind::Float(..) | BitPartKind::Unicode(..) => true,
        }
    }
}

impl BitPartKind {
    pub fn width(&self) -> Option<&BitWidth> {
        match self {
            Self::Integer(width, _) | Self::Float(width, _) | Self::Slice(width) => Some(width),
            Self::Unicode(..) => None,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Integer(..) => "integer",
            Self::Float(..) => "float",
            Self::Slice(..) => "binary",
            Self::Unicode(BitEncoding::Utf8, _) => "utf8",
            Self::Unicode(BitEncoding::Utf16, _) => "utf16",
            Self::Unicode(BitEncoding::Utf32, _) => "utf32",
        }
    }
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
            let (value, kind) = match segment {
                BuildSegment::Literal { value } => (
                    self.expression(value, caller, scope)?,
                    BitPartKind::Slice(BitWidth::Remaining(1)),
                ),
                BuildSegment::Integer { value, size, order } => {
                    let value = self.expression(value, caller, scope)?;
                    if !self
                        .shapes
                        .alternatives(&value.ty)
                        .iter()
                        .any(|ty| ty.is_integer())
                    {
                        return Err(self.reject(
                            "EXN-TYPE-UNRESOLVED",
                            "integer bit construction requires an integer value",
                            &value.span,
                        ));
                    }
                    let width = self.build_numeric_width(size, caller, scope)?;
                    (value, BitPartKind::Integer(width, *order))
                }
                BuildSegment::Float { value, size, order } => {
                    let value = self.expression(value, caller, scope)?;
                    if !self
                        .shapes
                        .alternatives(&value.ty)
                        .iter()
                        .all(|ty| matches!(ty, Type::Integer | Type::Float))
                    {
                        return Err(self.reject(
                            "EXN-TYPE-UNRESOLVED",
                            "float bit construction requires a number",
                            &value.span,
                        ));
                    }
                    let width = self.build_numeric_width(size, caller, scope)?;
                    self.record_capability(
                        Capability::BIT_FLOAT_CONSTRUCTION,
                        "float bit construction",
                    );
                    self.record_capability(
                        Capability::ENCODED_BIT_SEGMENTS,
                        "float bit construction",
                    );
                    (value, BitPartKind::Float(width, *order))
                }
                BuildSegment::Unicode {
                    value,
                    encoding,
                    order,
                } => {
                    let value = self.expression(value, caller, scope)?;
                    if !value.ty.is_integer() {
                        return Err(self.reject(
                            "EXN-TYPE-UNRESOLVED",
                            "Unicode bit construction requires an integer value",
                            &value.span,
                        ));
                    }
                    self.record_capability(
                        Capability::ENCODED_BIT_SEGMENTS,
                        "Unicode bit construction",
                    );
                    (value, BitPartKind::Unicode(*encoding, *order))
                }
                BuildSegment::Slice { value, size, unit } => {
                    let value = self.expression(value, caller, scope)?;
                    if !self
                        .shapes
                        .alternatives(&value.ty)
                        .iter()
                        .any(|ty| ty.is_bit_sequence())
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
                    (value, BitPartKind::Slice(width))
                }
                BuildSegment::Unsupported { span, description } => {
                    return Err(self.reject(
                        "EXN-UNSUPPORTED",
                        format!("{description} has no native lowering in this milestone"),
                        span,
                    ));
                }
            };
            let alignment = match &kind {
                BitPartKind::Float(..) | BitPartKind::Unicode(..) => Some(0),
                BitPartKind::Integer(BitWidth::Constant(width), _)
                | BitPartKind::Slice(BitWidth::Constant(width)) => Some(width % 8),
                BitPartKind::Integer(BitWidth::Sized { unit, .. }, _)
                | BitPartKind::Slice(BitWidth::Sized { unit, .. }) => (unit % 8 == 0).then_some(0),
                BitPartKind::Slice(BitWidth::Remaining(unit))
                    if unit % 8 == 0
                        || !self
                            .shapes
                            .alternatives(&value.ty)
                            .iter()
                            .any(|ty| ty.is_bitstring_type()) =>
                {
                    Some(0)
                }
                BitPartKind::Slice(BitWidth::Remaining(_)) => match &value.kind {
                    ExprKind::Bitstring { bits, .. } => Some(bits % 8),
                    _ => None,
                },
                BitPartKind::Integer(BitWidth::Remaining(_), _) => {
                    unreachable!("integer construction has a width")
                }
            };
            remainder = remainder
                .zip(alignment)
                .map(|(left, right)| (left + right) % 8);
            parts.push(BitPart { value, kind });
        }
        self.record_capability(Capability::BIT_WRITER, "bitstring construction");
        self.record_capability(Capability::BIT_SEGMENTS, "bitstring construction");
        self.record_capability(Capability::BIT_CONSTRUCTION, "<<>>");
        let ty = match remainder {
            Some(0) => Type::Binary,
            Some(_) => Type::Bitstring,
            None => self.shapes.union([Type::Binary, Type::Bitstring]),
        };
        Ok((ty, ExprKind::BitBuild(parts)))
    }

    fn build_numeric_width(
        &mut self,
        size: &NumericBitSize,
        caller: &FunctionId,
        scope: &[(u32, Type)],
    ) -> Result<BitWidth, Diagnostic> {
        match size {
            NumericBitSize::Fixed { width } => Ok(BitWidth::Constant(*width)),
            NumericBitSize::Variable { value, unit } => {
                self.build_width(value, *unit, caller, scope)
            }
        }
    }

    fn build_width(
        &mut self,
        size: &Expr,
        unit: usize,
        caller: &FunctionId,
        scope: &[(u32, Type)],
    ) -> Result<BitWidth, Diagnostic> {
        let size = self.expression(size, caller, scope)?;
        if !size.ty.is_integer() {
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
