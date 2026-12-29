use super::{
    Analyzer, BTreeMap, BitDecoder, BitPosition, BitSegment, BitWidth, Diagnostic, Expr, ExprKind,
    MatchCheck, MatchStep, Node, NumericBitSize, PatternNode, PatternPlan, PatternScope, Span,
    Subject, Type, TypedExpr, decode_hex,
};
use crate::analysis::Capability;

impl Analyzer<'_> {
    pub(super) fn bit_pattern(
        &mut self,
        segments: &[BitSegment],
        span: &Span,
        subject: &Subject,
        plan: &mut PatternPlan,
        scope: PatternScope<'_>,
    ) -> Result<bool, Diagnostic> {
        self.bit_segments(segments, span, subject, plan, scope, false)
            .map(|end| end.is_some())
    }

    pub(super) fn bit_segments(
        &mut self,
        segments: &[BitSegment],
        span: &Span,
        subject: &Subject,
        plan: &mut PatternPlan,
        scope: PatternScope<'_>,
        measure: bool,
    ) -> Result<Option<BitPosition>, Diagnostic> {
        let Some(subject) = self.narrow_subject(subject, plan, span, |ty, _| ty.is_bit_sequence())
        else {
            return Ok(None);
        };
        let check_each = measure
            || segments.iter().any(|segment| {
                matches!(
                    segment,
                    BitSegment::Slice { .. }
                        | BitSegment::Float { .. }
                        | BitSegment::Unicode { .. }
                        | BitSegment::Integer {
                            size: NumericBitSize::Variable { .. },
                            ..
                        }
                )
            });
        let check_index = plan.checks.len();
        let mut offset = BitPosition::Constant(0);
        for segment in segments {
            let start = offset;
            let (field, ty, step) = match segment {
                BitSegment::Integer {
                    span,
                    size,
                    order,
                    signed,
                    pattern,
                } => {
                    let Some(width) = self.numeric_bit_width(size, plan, scope)? else {
                        return Ok(None);
                    };
                    if matches!(size, NumericBitSize::Variable { .. }) {
                        self.record_capability(
                            Capability::VARIABLE_INTEGER_SEGMENTS,
                            "variable-width integer match",
                        );
                    }
                    let wide = !matches!(width, BitWidth::Constant(bits) if bits < 64 || (bits == 64 && *signed));
                    offset = self.bit_extent(&subject, plan, span, start, width, check_each)?;
                    (
                        pattern,
                        Type::Integer,
                        MatchStep::Bits {
                            start,
                            end: offset,
                            order: *order,
                            signed: *signed,
                            wide,
                        },
                    )
                }
                BitSegment::Float {
                    span,
                    size,
                    order,
                    pattern,
                } => {
                    let Some(width) = self.numeric_bit_width(size, plan, scope)? else {
                        return Ok(None);
                    };
                    offset = self.bit_extent(&subject, plan, span, start, width, true)?;
                    if measure {
                        continue;
                    }
                    let id = plan.slot();
                    plan.checks.push(MatchCheck::BitDecode {
                        value: subject.expression("bit-pattern-subject", span),
                        start,
                        decoder: BitDecoder::Float {
                            end: offset,
                            order: *order,
                        },
                        id,
                    });
                    self.record_capability(Capability::DECODED_BIT_SEGMENTS, "float bit field");
                    (
                        pattern,
                        Type::Float,
                        MatchStep::Decoded {
                            id,
                            ty: Type::Float,
                        },
                    )
                }
                BitSegment::Unicode {
                    span,
                    encoding,
                    order,
                    pattern,
                } => {
                    let id = plan.slot();
                    plan.checks.push(MatchCheck::BitDecode {
                        value: subject.expression("bit-pattern-subject", span),
                        start,
                        decoder: BitDecoder::Unicode {
                            encoding: *encoding,
                            order: *order,
                        },
                        id,
                    });
                    offset = BitPosition::SegmentEnd(id);
                    self.record_capability(Capability::DECODED_BIT_SEGMENTS, "Unicode bit field");
                    (
                        pattern,
                        Type::Integer,
                        MatchStep::Decoded {
                            id,
                            ty: Type::Integer,
                        },
                    )
                }
                BitSegment::LiteralBinary { span, hex } => {
                    let bytes = decode_hex(hex).ok_or_else(|| {
                        self.reject("EXN-INTERNAL", "invalid binary segment from frontend", span)
                    })?;
                    offset = self.bit_extent(
                        &subject,
                        plan,
                        span,
                        start,
                        BitWidth::Constant(bytes.len() * 8),
                        check_each,
                    )?;
                    if !measure {
                        plan.checks.push(MatchCheck::Predicate(TypedExpr {
                            id: "bit-pattern-binary".into(),
                            span: span.clone(),
                            ty: Type::ATOM,
                            kind: ExprKind::BitLiteralCheck {
                                value: Box::new(subject.expression("bit-pattern-subject", span)),
                                offset: start,
                                bytes,
                            },
                        }));
                    }
                    continue;
                }
                BitSegment::Slice {
                    span,
                    size,
                    unit,
                    pattern,
                } => {
                    if *unit == 0 {
                        return Err(self.reject(
                            "EXN-INTERNAL",
                            "bit segment unit must be positive",
                            span,
                        ));
                    }
                    let width = if let Some(size) = size {
                        let Some(width) = self.bit_width(size, *unit, plan, scope)? else {
                            return Ok(None);
                        };
                        width
                    } else {
                        BitWidth::Remaining(*unit)
                    };
                    let ty = match width {
                        BitWidth::Constant(bits) if bits % 8 == 0 => Type::Binary,
                        BitWidth::Constant(_) => Type::Bitstring,
                        _ if unit % 8 == 0 => Type::Binary,
                        _ => self.shapes.union([Type::Binary, Type::Bitstring]),
                    };
                    offset = self.bit_extent(&subject, plan, span, start, width, true)?;
                    if ty.is_binary() {
                        self.record_capability(
                            Capability::BINARY_SLICES,
                            "sized binary segments and tails",
                        );
                    } else {
                        self.record_capability(
                            Capability::BITSTRING_SLICES,
                            "sized bitstring segments and tails",
                        );
                    }
                    (
                        pattern,
                        ty,
                        MatchStep::Slice {
                            start,
                            end: offset,
                            ty,
                        },
                    )
                }
                BitSegment::Unsupported { span, description } => {
                    return Err(self.reject(
                        "EXN-PATTERN",
                        format!("{description} has no native lowering in this milestone"),
                        span,
                    ));
                }
            };
            let mut steps = subject.steps.clone();
            steps.push(step);
            let field_subject = Subject {
                index: subject.index,
                ty,
                steps,
            };
            if measure {
                if let PatternNode::Variable {
                    version: Some(version),
                } = &field.node
                {
                    plan.bindings
                        .entry(*version)
                        .or_insert_with(|| (field_subject, field.span.clone()));
                }
            } else if !self.pattern(field, &field_subject, plan, scope)? {
                return Ok(None);
            }
        }
        self.record_capability(Capability::BIT_SEGMENTS, "binary or bitstring pattern");
        if measure {
            return Ok(Some(offset));
        }
        let length_index = if check_each {
            plan.checks.len()
        } else {
            check_index
        };
        plan.checks.insert(
            length_index,
            MatchCheck::Predicate(TypedExpr {
                id: "bit-pattern-length".into(),
                span: span.clone(),
                ty: Type::ATOM,
                kind: ExprKind::BitLengthCheck {
                    value: Box::new(subject.expression("bit-pattern-subject", span)),
                    width: offset,
                },
            }),
        );
        Ok(Some(offset))
    }

    fn bit_width(
        &mut self,
        size: &Expr,
        unit: usize,
        plan: &PatternPlan,
        scope: PatternScope<'_>,
    ) -> Result<Option<BitWidth>, Diagnostic> {
        let PatternScope { caller, outer } = scope;
        let value = match &size.node {
            Node::Integer { decimal } => {
                return Ok(decimal
                    .parse::<usize>()
                    .ok()
                    .and_then(|size| size.checked_mul(unit))
                    .map(BitWidth::Constant));
            }
            Node::Variable { version } => match plan.bindings.get(version) {
                Some((subject, _)) => subject.expression(&size.id, &size.span),
                None => self.expression(size, caller, outer)?,
            },
            _ => self.expression(size, caller, &plan.scope(outer))?,
        };
        if !self
            .shapes
            .alternatives(&value.ty)
            .iter()
            .any(|ty| ty.is_integer())
        {
            return Ok(None);
        }
        let mut bindings = BTreeMap::new();
        value.walk(&mut |expr| {
            if let ExprKind::Variable(version) = expr.kind
                && let Some((subject, _)) = plan.bindings.get(&version)
            {
                bindings
                    .entry(version)
                    .or_insert_with(|| subject.expression(&expr.id, &expr.span));
            }
        });
        Ok(Some(BitWidth::Sized {
            value: Box::new(value),
            unit,
            bindings: bindings.into_iter().collect(),
        }))
    }

    fn numeric_bit_width(
        &mut self,
        size: &NumericBitSize,
        plan: &PatternPlan,
        scope: PatternScope<'_>,
    ) -> Result<Option<BitWidth>, Diagnostic> {
        match size {
            NumericBitSize::Fixed { width } => Ok(Some(BitWidth::Constant(*width))),
            NumericBitSize::Variable { value, unit } => self.bit_width(value, *unit, plan, scope),
        }
    }

    fn bit_extent(
        &self,
        subject: &Subject,
        plan: &mut PatternPlan,
        span: &Span,
        start: BitPosition,
        width: BitWidth,
        check_each: bool,
    ) -> Result<BitPosition, Diagnostic> {
        let fixed_end =
            if let (BitPosition::Constant(start), BitWidth::Constant(width)) = (start, &width) {
                let end = start.checked_add(*width).map(BitPosition::Constant);
                if !check_each && end.is_none() {
                    return Err(self.reject(
                        "EXN-PATTERN",
                        "bit segment widths exceed the native size range",
                        span,
                    ));
                }
                end
            } else {
                None
            };
        if !check_each && let Some(end) = fixed_end {
            return Ok(end);
        }
        // Adjacent fixed fields on one subject need a single prefix bound.
        // Intervening literal, guard, or decoder checks stop this fusion.
        // Their order and failure behavior therefore remain unchanged.
        if let (BitPosition::Constant(start), Some(BitPosition::Constant(end))) = (start, fixed_end)
            && subject.steps.is_empty()
            && let Some(MatchCheck::BitExtent {
                value,
                start: BitPosition::Constant(previous_start),
                width: BitWidth::Constant(previous_width),
                ..
            }) = plan.checks.last_mut()
            && matches!(&value.kind, ExprKind::CaseValue { subject: previous, steps } if *previous == subject.index && steps.is_empty())
            && previous_start.checked_add(*previous_width) == Some(start)
        {
            *previous_width = end - *previous_start;
            return Ok(BitPosition::Constant(end));
        }
        let id = plan.slot();
        plan.checks.push(MatchCheck::BitExtent {
            value: subject.expression("bit-pattern-subject", span),
            start,
            width,
            id,
        });
        // Keep constant offsets in extraction even when an ordered length
        // check is required. This exposes fixed-width native loads to LLVM.
        Ok(fixed_end.unwrap_or(BitPosition::SegmentEnd(id)))
    }
}
