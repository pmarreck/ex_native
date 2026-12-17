//! `<<>>`: building bitstrings from segments, matching them in patterns,
//! and taking them apart in a comprehension's generator.
//!
//! Expansion gives every segment its type, `{:"::", meta, [value, spec]}`
//! with the spec a tree of `-` over `integer`, `float`, `binary`,
//! `bitstring`, `utf8`, `utf16` or `utf32`, `signed` or `unsigned`, `big`,
//! `little` or `native` (little, on the hosts ExNative compiles on), and
//! `size(n)` and `unit(n)`. A segment that cannot be built raises
//! `badarg`; one that cannot match fails the match.

use exnative_syntax::term::{Integer, Term};

use crate::ast::{atom, list, triple, version};
use crate::bigint::Big;
use crate::bits::Bits;
use crate::eval::Frame;
use crate::half;
use crate::value::{Bindings, Value};
use crate::{Evaluated, error, unsupported};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Integer,
    Float,
    Binary,
    Bitstring,
    Utf8,
    Utf16,
    Utf32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Big,
    Little,
    Native,
}

pub struct Spec<'t> {
    pub kind: Kind,
    pub size: Option<&'t Term>,
    unit: Option<usize>,
    pub signed: bool,
    pub order: Order,
}

fn badarg<T>() -> Evaluated<T> {
    error(Value::atom("badarg"))
}

/// A segment's value and spec.
pub fn segment(term: &Term) -> Evaluated<(&Term, Spec<'_>)> {
    let Some((name, _, args)) = triple(term) else {
        return unsupported("a bitstring segment without its type");
    };
    let (Some("::"), Some([value, spec_term])) = (atom(name), list(args)) else {
        return unsupported("a bitstring segment without its type");
    };
    let mut spec = Spec {
        kind: Kind::Integer,
        size: None,
        unit: None,
        signed: false,
        order: Order::Big,
    };
    read_spec(spec_term, &mut spec)?;
    Ok((value, spec))
}

fn read_spec<'t>(term: &'t Term, spec: &mut Spec<'t>) -> Evaluated<()> {
    let Some((Term::Atom(name), _, args)) = triple(term) else {
        return unsupported("a bitstring type of another shape");
    };
    match (name.as_str(), list(args)) {
        ("-", Some([left, right])) => {
            read_spec(left, spec)?;
            read_spec(right, spec)?;
        }
        ("size", Some([size])) => spec.size = Some(size),
        ("unit", Some([Term::Integer(Integer::Small(unit))])) => spec.unit = Some(*unit as usize),
        ("integer", None) => spec.kind = Kind::Integer,
        ("float", None) => spec.kind = Kind::Float,
        ("binary" | "bytes", None) => spec.kind = Kind::Binary,
        ("bitstring" | "bits", None) => spec.kind = Kind::Bitstring,
        ("utf8", None) => spec.kind = Kind::Utf8,
        ("utf16", None) => spec.kind = Kind::Utf16,
        ("utf32", None) => spec.kind = Kind::Utf32,
        ("signed", None) => spec.signed = true,
        ("unsigned", None) => spec.signed = false,
        ("big", None) => spec.order = Order::Big,
        ("little", None) => spec.order = Order::Little,
        ("native", None) => spec.order = Order::Native,
        (other, _) => return unsupported(format!("the bitstring type {other}")),
    }
    Ok(())
}

impl Spec<'_> {
    fn little(&self) -> bool {
        match self.order {
            Order::Big => false,
            Order::Little => true,
            Order::Native => cfg!(target_endian = "little"),
        }
    }

    pub fn unit(&self) -> usize {
        self.unit.unwrap_or(match self.kind {
            Kind::Binary => 8,
            _ => 1,
        })
    }

    /// The default size, in units, of a segment with none.
    pub fn default_size(&self) -> Option<i64> {
        match self.kind {
            Kind::Integer => Some(8),
            Kind::Float => Some(64),
            _ => None,
        }
    }
}

/// The bytes of a codepoint in UTF-8, UTF-16 or UTF-32, or `None` for an
/// integer that is not one.
fn encode_utf(kind: Kind, codepoint: &Value, little: bool) -> Option<Vec<u8>> {
    // A string literal's characters, each encoded.
    if let Value::Binary(bytes) = codepoint {
        let mut encoded = Vec::new();
        for character in std::str::from_utf8(bytes).ok()?.chars() {
            encoded.extend(encode_utf(
                kind,
                &Value::Int(i64::from(u32::from(character))),
                little,
            )?);
        }
        return Some(encoded);
    }
    let Value::Int(codepoint) = codepoint else {
        return None;
    };
    let character = char::from_u32(u32::try_from(*codepoint).ok()?)?;
    let mut bytes = match kind {
        Kind::Utf8 => return Some(character.to_string().into_bytes()),
        Kind::Utf16 => {
            let mut units = [0u16; 2];
            character
                .encode_utf16(&mut units)
                .iter()
                .flat_map(|unit| {
                    if little {
                        unit.to_le_bytes()
                    } else {
                        unit.to_be_bytes()
                    }
                })
                .collect::<Vec<u8>>()
        }
        _ => (character as u32).to_be_bytes().to_vec(),
    };
    if kind == Kind::Utf32 && little {
        bytes.reverse();
    }
    Some(bytes)
}

/// The bits of an integer segment: big-endian, or little-endian.
pub fn integer_bits(value: &Big, size: usize, little: bool) -> Evaluated<Bits> {
    let mut bits = Bits::default();
    bits.push_integer(value, size);
    Ok(if little { little_endian(&bits) } else { bits })
}

/// A little-endian integer's bits from its big-endian ones, as Erlang
/// lays them out: the least significant byte first, then the next, and
/// the bits above the last whole byte, fewer than eight, last.
fn little_endian(big: &Bits) -> Bits {
    let partial = big.len() % 8;
    let mut little = Bits::default();
    let mut end = big.len();
    while end >= partial + 8 {
        little.push_bits(&big.slice(end - 8, 8));
        end -= 8;
    }
    little.push_bits(&big.slice(0, partial));
    little
}

/// A little-endian integer's big-endian bits: [`little_endian`] undone.
fn big_endian(little: &Bits) -> Bits {
    let whole = little.len() / 8;
    let mut big = little.slice(whole * 8, little.len() % 8);
    for byte in (0..whole).rev() {
        big.push_bits(&little.slice(byte * 8, 8));
    }
    big
}

fn float_bits(value: f64, size: usize, little: bool) -> Evaluated<Option<Bits>> {
    let mut bytes = match size {
        64 => value.to_be_bytes().to_vec(),
        // A value past the largest 32-bit float becomes infinity, as
        // Erlang builds it.
        32 => (value as f32).to_be_bytes().to_vec(),
        16 => half::to_bits(value).to_be_bytes().to_vec(),
        _ => return Ok(None),
    };
    if little {
        bytes.reverse();
    }
    Ok(Some(Bits::from_bytes(bytes)))
}

impl Frame<'_> {
    /// `<<segments>>`.
    pub(crate) fn bitstring(&mut self, segments: &[Term]) -> Evaluated<Value> {
        let mut built = Bits::default();
        for term in segments {
            let (value, spec) = segment(term)?;
            let value = self.expr(value)?;
            let size = match spec.size {
                Some(size) => match self.expr(size)? {
                    Value::Int(size) if size >= 0 => {
                        let Some(width) = (size as usize).checked_mul(spec.unit()) else {
                            return error(Value::atom("system_limit"));
                        };
                        Some(width)
                    }
                    _ => return badarg(),
                },
                None => spec.default_size().map(|size| size as usize * spec.unit()),
            };
            let bits = match spec.kind {
                Kind::Integer => match value.as_big() {
                    Some(integer) => integer_bits(&integer, size.unwrap_or(8), spec.little())?,
                    None => return badarg(),
                },
                Kind::Float => {
                    let float = match &value {
                        Value::Float(float) => Some(*float),
                        Value::Int(integer) => Some(*integer as f64),
                        Value::Big(integer) => integer.to_f64(),
                        _ => None,
                    };
                    match float.map(|float| float_bits(float, size.unwrap_or(64), spec.little())) {
                        Some(bits) => match bits? {
                            Some(bits) => bits,
                            None => return badarg(),
                        },
                        None => return badarg(),
                    }
                }
                Kind::Binary | Kind::Bitstring => {
                    let Some(whole) = value.as_bits() else {
                        return badarg();
                    };
                    if spec.kind == Kind::Binary && size.is_none() && whole.len() % 8 != 0 {
                        return badarg();
                    }
                    match size {
                        Some(size) if size > whole.len() => return badarg(),
                        Some(size) => whole.slice(0, size),
                        None => whole,
                    }
                }
                Kind::Utf8 | Kind::Utf16 | Kind::Utf32 => {
                    match encode_utf(spec.kind, &value, spec.little()) {
                        Some(bytes) => Bits::from_bytes(bytes),
                        None => return badarg(),
                    }
                }
            };
            built.push_bits(&bits);
        }
        Ok(Value::bitstring(built))
    }

    /// Whether `value` matches the pattern `<<segments>>`.
    pub(crate) fn match_bitstring(
        &self,
        segments: &[Term],
        value: &Value,
        bound: &mut Bindings,
    ) -> Evaluated<bool> {
        let Some(bits) = value.as_bits() else {
            return Ok(false);
        };
        Ok(self.match_segments(segments, &bits, 0, bound, false)? == Some((bits.len(), true)))
    }

    /// Matches `segments` against `bits` from `from`: where the frame ends
    /// and whether its patterns match. A generator skips a complete frame
    /// on mismatch and stops if a segment cannot be decoded.
    pub(crate) fn match_segments(
        &self,
        segments: &[Term],
        bits: &Bits,
        from: usize,
        bound: &mut Bindings,
        generator: bool,
    ) -> Evaluated<Option<(usize, bool)>> {
        let mut at = from;
        let mut matched = true;
        for term in segments {
            let (pattern, spec) = segment(term)?;
            let size = match spec.size {
                Some(size) => match self.size_of(size, bound)? {
                    Some(size) => {
                        let Some(width) = size.checked_mul(spec.unit()) else {
                            return Ok(None);
                        };
                        Some(width)
                    }
                    None => return Ok(None),
                },
                // A literal string matches its own bytes.
                None if matches!(pattern, Term::Binary(_)) => match pattern {
                    Term::Binary(bytes) => Some(bytes.len() * 8),
                    _ => None,
                },
                None => spec.default_size().map(|size| size as usize * spec.unit()),
            };
            let rest = bits.len() - at;
            let (value, taken) = match spec.kind {
                Kind::Integer => {
                    let size = size.unwrap_or(8);
                    if size > rest {
                        return Ok(None);
                    }
                    let mut taken = bits.slice(at, size);
                    if spec.little() {
                        taken = big_endian(&taken);
                    }
                    let integer = if spec.signed {
                        taken.read_signed(0, size)
                    } else {
                        taken.read_unsigned(0, size)
                    };
                    (Value::integer(integer), size)
                }
                Kind::Float => {
                    let size = size.unwrap_or(64);
                    if size > rest {
                        return Ok(None);
                    }
                    let Some(mut bytes) = bits.read_bytes(at, size / 8).filter(|_| size % 8 == 0)
                    else {
                        return Ok(None);
                    };
                    if spec.little() {
                        bytes.reverse();
                    }
                    let float = match size {
                        64 => f64::from_be_bytes(bytes.try_into().unwrap_or_default()),
                        32 => f64::from(f32::from_be_bytes(bytes.try_into().unwrap_or_default())),
                        16 => match half::from_bits(u16::from_be_bytes(
                            bytes.try_into().unwrap_or_default(),
                        )) {
                            Some(value) => value,
                            None => return Ok(None),
                        },
                        _ => return Ok(None),
                    };
                    if !float.is_finite() {
                        return Ok(None);
                    }
                    (Value::Float(float), size)
                }
                Kind::Binary | Kind::Bitstring => {
                    let size = match size {
                        Some(size) if size > rest => return Ok(None),
                        Some(size) => size,
                        None => rest,
                    };
                    if spec.kind == Kind::Binary && size % 8 != 0 {
                        return Ok(None);
                    }
                    (Value::bitstring(bits.slice(at, size)), size)
                }
                Kind::Utf8 | Kind::Utf16 | Kind::Utf32 => {
                    match decode_utf(spec.kind, bits, at, spec.little()) {
                        Some((codepoint, taken)) => (Value::Int(i64::from(codepoint)), taken),
                        None => return Ok(None),
                    }
                }
            };
            if !self.matches(pattern, &value, bound)? {
                if !generator {
                    return Ok(None);
                }
                matched = false;
            }
            at += taken;
        }
        Ok(Some((at, matched)))
    }

    /// A pattern segment's size, from a literal or a variable bound
    /// before; `None` for a negative one, which matches nothing.
    fn size_of(&self, size: &Term, bound: &Bindings) -> Evaluated<Option<usize>> {
        let value = match size {
            Term::Integer(Integer::Small(size)) => Value::Int(*size),
            _ => match triple(size) {
                Some((op, _, args)) if atom(op) == Some("^") => {
                    let Some([pinned]) = list(args) else {
                        return unsupported("an invalid pin in a pattern size");
                    };
                    let Some((Term::Atom(name), meta, Term::Atom(_))) = triple(pinned) else {
                        return unsupported("a pinned size that is not a variable");
                    };
                    // A pin always reads the enclosing scope, including
                    // when an earlier segment bound the same name.
                    let key = (name.clone(), version(meta).unwrap_or(-1));
                    match self.bindings.get(&key) {
                        Some(value) => value.clone(),
                        None => return unsupported(format!("unbound pinned size {name}")),
                    }
                }
                Some((Term::Atom(name), meta, Term::Atom(_))) => {
                    let key = (name.clone(), version(meta).unwrap_or(-1));
                    match bound.get(&key).or_else(|| self.bindings.get(&key)) {
                        Some(value) => value.clone(),
                        None => {
                            return unsupported(format!("the size {name}, a variable not bound"));
                        }
                    }
                }
                _ => return unsupported("a pattern size that is neither a literal nor a variable"),
            },
        };
        match value {
            Value::Int(size) if size >= 0 => Ok(Some(size as usize)),
            // A bad size makes this pattern fail, including integers
            // too large to fit in any representable input.
            _ => Ok(None),
        }
    }
}

/// A codepoint at bit `from`, and how many bits it takes.
fn decode_utf(kind: Kind, bits: &Bits, from: usize, little: bool) -> Option<(u32, usize)> {
    match kind {
        Kind::Utf8 => {
            let first = bits.read_bytes(from, 1)?[0];
            let len = match first {
                0x00..=0x7f => 1,
                0xc0..=0xdf => 2,
                0xe0..=0xef => 3,
                0xf0..=0xf7 => 4,
                _ => return None,
            };
            let bytes = bits.read_bytes(from, len)?;
            let text = std::str::from_utf8(&bytes).ok()?;
            Some((text.chars().next()? as u32, len * 8))
        }
        Kind::Utf16 => {
            let unit = |at: usize| -> Option<u16> {
                let bytes: [u8; 2] = bits.read_bytes(at, 2)?.try_into().ok()?;
                Some(if little {
                    u16::from_le_bytes(bytes)
                } else {
                    u16::from_be_bytes(bytes)
                })
            };
            let first = unit(from)?;
            if (0xd800..0xdc00).contains(&first) {
                let second = unit(from + 16)?;
                let character = char::decode_utf16([first, second]).next()?.ok()?;
                Some((character as u32, 32))
            } else {
                let character = char::decode_utf16([first]).next()?.ok()?;
                Some((character as u32, 16))
            }
        }
        _ => {
            let bytes: [u8; 4] = bits.read_bytes(from, 4)?.try_into().ok()?;
            let codepoint = if little {
                u32::from_le_bytes(bytes)
            } else {
                u32::from_be_bytes(bytes)
            };
            char::from_u32(codepoint).map(|character| (character as u32, 32))
        }
    }
}
