//! Segment syntax is shared with compile-time evaluation. Leave native
//! byte order for the target, including when the value is a literal.
use super::{Lowering, expression, location, patterns};
use crate::diagnostic::Span;
use crate::wire::{BitEncoding, BitOrder, BitSegment, BuildSegment, Expr, Node, NumericBitSize};
use exnative_eval::bigint::Big;
use exnative_eval::binaries::{Kind, Order, Spec, integer_bits, segment};
use exnative_eval::bits::Bits;
use exnative_expander::meta::{atom, list, triple};
use exnative_syntax::term::{Integer, Term};
use std::fmt::Write;

pub(super) fn hex(bytes: &[u8]) -> String {
    let mut hex = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        write!(&mut hex, "{b:02x}").unwrap();
    }
    hex
}

fn literal(bits: Bits) -> Node {
    let (bytes, bit_length) = bits.into_parts();
    let hex = hex(&bytes);
    if bit_length.is_multiple_of(8) {
        Node::Binary { hex }
    } else {
        Node::Bitstring { bit_length, hex }
    }
}

fn order(spec: &Spec<'_>) -> BitOrder {
    match spec.order {
        Order::Big => BitOrder::Big,
        Order::Little => BitOrder::Little,
        Order::Native => BitOrder::Native,
    }
}

fn encoding(kind: Kind) -> BitEncoding {
    match kind {
        Kind::Utf8 => BitEncoding::Utf8,
        Kind::Utf16 => BitEncoding::Utf16,
        Kind::Utf32 => BitEncoding::Utf32,
        _ => unreachable!("only Unicode segments have a character encoding"),
    }
}

fn width(spec: &Spec<'_>) -> Option<usize> {
    let size = match spec.size {
        None => spec.default_size()?,
        Some(Term::Integer(Integer::Small(n))) => *n,
        _ => return None,
    };
    usize::try_from(size).ok()?.checked_mul(spec.unit())
}

fn constant(value: &Term, spec: &Spec<'_>) -> Option<Bits> {
    if let Term::Binary(bytes) = value
        && spec.kind == Kind::Binary
        && spec.size.is_none()
    {
        return Some(Bits::from_bytes(bytes.clone()));
    }
    if spec.kind != Kind::Integer || spec.order == Order::Native {
        return None;
    }
    let width = width(spec).filter(|w| *w <= 64)?;
    let value = match value {
        Term::Integer(Integer::Small(i)) => Big::from_i64(*i),
        Term::Integer(Integer::Big {
            negative,
            magnitude,
        }) => Big::from_le_bytes(*negative, magnitude),
        _ => return None,
    };
    integer_bits(&value, width, spec.order == Order::Little).ok()
}

// Pins in size expressions are reads of bindings from before the match.
fn unpin(term: &mut Term) {
    if let Some((op, _, args)) = triple(term)
        && atom(op) == Some("^")
        && let Some([var]) = list(args)
    {
        *term = var.clone();
    } else if let Term::Tuple(items) | Term::List { items, .. } = term {
        for item in items {
            unpin(item)
        }
    }
}

fn size(
    spec: &Spec<'_>,
    id: &str,
    origin: &Span,
    refs: &mut Lowering,
) -> Result<Option<Expr>, String> {
    spec.size
        .map(|term| {
            let mut term = term.clone();
            unpin(&mut term);
            expression(&term, format!("{id}.size"), origin, refs)
        })
        .transpose()
}

fn numeric(
    spec: &Spec<'_>,
    id: &str,
    origin: &Span,
    refs: &mut Lowering,
) -> Result<NumericBitSize, String> {
    if let Some(width) = width(spec) {
        return Ok(NumericBitSize::Fixed { width });
    }
    let value = Box::new(size(spec, id, origin, refs)?.ok_or("missing numeric size")?);
    Ok(NumericBitSize::Variable {
        value,
        unit: spec.unit(),
    })
}

fn part<'a>(term: &'a Term, origin: &Span) -> Result<(&'a Term, Spec<'a>, Span), String> {
    let (value, spec) = segment(term).map_err(|error| format!("invalid bitstring: {error:?}"))?;
    let (_, meta, _) = triple(term).ok_or("missing segment metadata")?;
    Ok((value, spec, location(meta, origin)))
}

pub(super) fn build(
    terms: &[Term],
    id: &str,
    origin: &Span,
    refs: &mut Lowering,
) -> Result<Node, String> {
    let mut segments = Vec::new();
    let mut folded = Some(Bits::default());
    for (i, term) in terms.iter().enumerate() {
        let id = format!("{id}.{i}");
        let (value, spec, span) = part(term, origin)?;
        if let Some(bits) = constant(value, &spec) {
            if let Some(total) = &mut folded {
                total.push_bits(&bits);
            }
            segments.push(BuildSegment::Literal {
                value: Expr {
                    id,
                    span,
                    node: literal(bits),
                },
            });
            continue;
        }
        folded = None;
        let value = expression(value, format!("{id}.value"), &span, refs)?;
        let order = order(&spec);
        segments.push(match spec.kind {
            Kind::Binary | Kind::Bitstring => BuildSegment::Slice {
                value,
                size: size(&spec, &id, &span, refs)?,
                unit: spec.unit(),
            },
            Kind::Integer => BuildSegment::Integer {
                value,
                size: numeric(&spec, &id, &span, refs)?,
                order,
            },
            Kind::Float => BuildSegment::Float {
                value,
                size: numeric(&spec, &id, &span, refs)?,
                order,
            },
            kind => BuildSegment::Unicode {
                value,
                encoding: encoding(kind),
                order,
            },
        });
    }
    Ok(match folded {
        Some(bits) => literal(bits),
        None => Node::BitBuild { segments },
    })
}

pub(super) fn matches(
    terms: &[Term],
    id: &str,
    origin: &Span,
    refs: &mut Lowering,
) -> Result<Vec<BitSegment>, String> {
    let mut segments = Vec::new();
    for (i, term) in terms.iter().enumerate() {
        let id = format!("{id}.{i}");
        let (value, spec, span) = part(term, origin)?;
        if let Term::Binary(bytes) = value
            && spec.kind == Kind::Binary
            && spec.size.is_none()
        {
            segments.push(BitSegment::LiteralBinary {
                span,
                hex: hex(bytes),
            });
            continue;
        }
        let pattern = patterns::pattern(value, id.clone(), &span, refs)?;
        let order = order(&spec);
        segments.push(match spec.kind {
            Kind::Binary | Kind::Bitstring => BitSegment::Slice {
                size: size(&spec, &id, &span, refs)?,
                span,
                unit: spec.unit(),
                pattern,
            },
            Kind::Integer => BitSegment::Integer {
                size: numeric(&spec, &id, &span, refs)?,
                span,
                order,
                signed: spec.signed,
                pattern,
            },
            Kind::Float => BitSegment::Float {
                size: numeric(&spec, &id, &span, refs)?,
                span,
                order,
                pattern,
            },
            kind => BitSegment::Unicode {
                span,
                encoding: encoding(kind),
                order,
                pattern,
            },
        });
    }
    Ok(segments)
}

/// A map key is matched as one value, including the number of significant
/// bits in its last byte. Leave variable segments to normal pattern handling.
pub(super) fn key(terms: &[Term]) -> Option<Node> {
    constant_parts(terms).map(literal)
}

pub(super) fn constant_parts(terms: &[Term]) -> Option<Bits> {
    let mut bits = Bits::default();
    for term in terms {
        let (value, spec) = segment(term).ok()?;
        bits.push_bits(&constant(value, &spec)?);
    }
    Some(bits)
}
