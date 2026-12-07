//! The external term format, as `:erlang.term_to_binary(term, [:deterministic])`
//! writes it on OTP 26 and later (minor version 2: UTF-8 atoms, IEEE floats).
//!
//! The oracle records pinned Elixir's parser output in this format, so the
//! encoder must reproduce it byte for byte. Its test is the oracle itself:
//! decoding every recorded tree and encoding it again gives the same bytes.

use crate::term::{Integer, Term};

const VERSION: u8 = 131;
const NEW_FLOAT: u8 = 70;
const BIT_BINARY: u8 = 77;
const SMALL_INTEGER: u8 = 97;
const INTEGER: u8 = 98;
const ATOM_LATIN1: u8 = 100;
const SMALL_TUPLE: u8 = 104;
const LARGE_TUPLE: u8 = 105;
const NIL: u8 = 106;
const STRING: u8 = 107;
const LIST: u8 = 108;
const BINARY: u8 = 109;
const SMALL_BIG: u8 = 110;
const LARGE_BIG: u8 = 111;
const SMALL_ATOM_LATIN1: u8 = 115;
const MAP: u8 = 116;
const ATOM_UTF8: u8 = 118;
const SMALL_ATOM_UTF8: u8 = 119;

/// Encodes a term with its version byte.
pub fn encode(term: &Term) -> Vec<u8> {
    let mut out = vec![VERSION];
    encode_into(term, &mut out);
    out
}

fn encode_into(term: &Term, out: &mut Vec<u8>) {
    match term {
        Term::Atom(name) => {
            let bytes = name.as_bytes();
            if let Ok(length) = u8::try_from(bytes.len()) {
                out.extend([SMALL_ATOM_UTF8, length]);
            } else {
                out.push(ATOM_UTF8);
                out.extend((bytes.len() as u16).to_be_bytes());
            }
            out.extend(bytes);
        }
        Term::Integer(integer) => encode_integer(integer, out),
        Term::Float(value) => {
            out.push(NEW_FLOAT);
            out.extend(value.to_bits().to_be_bytes());
        }
        Term::Binary(bytes) => {
            out.push(BINARY);
            out.extend((bytes.len() as u32).to_be_bytes());
            out.extend(bytes);
        }
        Term::BitBinary { bytes, bits } => {
            out.push(BIT_BINARY);
            out.extend((bytes.len() as u32).to_be_bytes());
            out.push(*bits);
            out.extend(bytes);
        }
        Term::List { items, tail } => encode_list(items, tail.as_deref(), out),
        Term::Tuple(items) => {
            if let Ok(arity) = u8::try_from(items.len()) {
                out.extend([SMALL_TUPLE, arity]);
            } else {
                out.push(LARGE_TUPLE);
                out.extend((items.len() as u32).to_be_bytes());
            }
            for item in items {
                encode_into(item, out);
            }
        }
        Term::Map(entries) => {
            out.push(MAP);
            out.extend((entries.len() as u32).to_be_bytes());
            for (key, value) in entries {
                encode_into(key, out);
                encode_into(value, out);
            }
        }
    }
}

fn encode_integer(integer: &Integer, out: &mut Vec<u8>) {
    if let Integer::Small(value) = *integer {
        if let Ok(byte) = u8::try_from(value) {
            out.extend([SMALL_INTEGER, byte]);
            return;
        }
        if let Ok(word) = i32::try_from(value) {
            out.push(INTEGER);
            out.extend(word.to_be_bytes());
            return;
        }
    }
    let (negative, magnitude) = integer.sign_and_magnitude();
    if let Ok(length) = u8::try_from(magnitude.len()) {
        out.extend([SMALL_BIG, length]);
    } else {
        out.push(LARGE_BIG);
        out.extend((magnitude.len() as u32).to_be_bytes());
    }
    out.push(u8::from(negative));
    out.extend(magnitude);
}

fn encode_list(items: &[Term], tail: Option<&Term>, out: &mut Vec<u8>) {
    if items.is_empty() {
        match tail {
            None => out.push(NIL),
            Some(tail) => encode_into(tail, out),
        }
        return;
    }
    let bytes: Option<Vec<u8>> = if tail.is_none() && items.len() <= usize::from(u16::MAX) {
        items
            .iter()
            .map(|item| match item {
                Term::Integer(Integer::Small(value)) => u8::try_from(*value).ok(),
                _ => None,
            })
            .collect()
    } else {
        None
    };
    if let Some(bytes) = bytes {
        out.push(STRING);
        out.extend((bytes.len() as u16).to_be_bytes());
        out.extend(bytes);
        return;
    }
    out.push(LIST);
    out.extend((items.len() as u32).to_be_bytes());
    for item in items {
        encode_into(item, out);
    }
    match tail {
        None => out.push(NIL),
        Some(tail) => encode_into(tail, out),
    }
}

/// Why a byte sequence is not a term this decoder reads.
#[derive(Debug, PartialEq, Eq)]
pub struct DecodeError {
    pub offset: usize,
    pub reason: &'static str,
}

/// Decodes one term with its version byte; the input must hold nothing else.
pub fn decode(bytes: &[u8]) -> Result<Term, DecodeError> {
    let mut reader = Reader { bytes, offset: 0 };
    if reader.byte()? != VERSION {
        return Err(reader.error("unknown version"));
    }
    let term = reader.term()?;
    if reader.offset != bytes.len() {
        return Err(reader.error("trailing bytes"));
    }
    Ok(term)
}

struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl Reader<'_> {
    fn error(&self, reason: &'static str) -> DecodeError {
        DecodeError {
            offset: self.offset,
            reason,
        }
    }

    fn take(&mut self, count: usize) -> Result<&[u8], DecodeError> {
        let end = self
            .offset
            .checked_add(count)
            .filter(|&end| end <= self.bytes.len());
        let end = end.ok_or_else(|| self.error("truncated"))?;
        let slice = &self.bytes[self.offset..end];
        self.offset = end;
        Ok(slice)
    }

    fn byte(&mut self) -> Result<u8, DecodeError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<usize, DecodeError> {
        let bytes = self.take(2)?;
        Ok(usize::from(u16::from_be_bytes([bytes[0], bytes[1]])))
    }

    fn u32(&mut self) -> Result<usize, DecodeError> {
        let bytes = self.take(4)?;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize)
    }

    fn text(&mut self, length: usize, utf8: bool) -> Result<String, DecodeError> {
        let bytes = self.take(length)?;
        if utf8 {
            String::from_utf8(bytes.to_vec()).map_err(|_| self.error("atom is not UTF-8"))
        } else {
            Ok(bytes.iter().map(|&byte| char::from(byte)).collect())
        }
    }

    fn term(&mut self) -> Result<Term, DecodeError> {
        let tag = self.byte()?;
        Ok(match tag {
            SMALL_INTEGER => Term::int(i64::from(self.byte()?)),
            INTEGER => {
                let bytes = self.take(4)?;
                Term::int(i64::from(i32::from_be_bytes([
                    bytes[0], bytes[1], bytes[2], bytes[3],
                ])))
            }
            SMALL_BIG | LARGE_BIG => {
                let length = if tag == SMALL_BIG {
                    usize::from(self.byte()?)
                } else {
                    self.u32()?
                };
                let negative = self.byte()? != 0;
                let magnitude = self.take(length)?.to_vec();
                Term::Integer(Integer::from_magnitude(negative, magnitude))
            }
            NEW_FLOAT => {
                let bytes = self.take(8)?;
                let mut word = [0u8; 8];
                word.copy_from_slice(bytes);
                Term::Float(f64::from_bits(u64::from_be_bytes(word)))
            }
            SMALL_ATOM_UTF8 | SMALL_ATOM_LATIN1 => {
                let length = usize::from(self.byte()?);
                Term::Atom(self.text(length, tag == SMALL_ATOM_UTF8)?)
            }
            ATOM_UTF8 | ATOM_LATIN1 => {
                let length = self.u16()?;
                Term::Atom(self.text(length, tag == ATOM_UTF8)?)
            }
            BINARY => {
                let length = self.u32()?;
                Term::Binary(self.take(length)?.to_vec())
            }
            BIT_BINARY => {
                let length = self.u32()?;
                let bits = self.byte()?;
                Term::BitBinary {
                    bytes: self.take(length)?.to_vec(),
                    bits,
                }
            }
            SMALL_TUPLE | LARGE_TUPLE => {
                let arity = if tag == SMALL_TUPLE {
                    usize::from(self.byte()?)
                } else {
                    self.u32()?
                };
                Term::Tuple((0..arity).map(|_| self.term()).collect::<Result<_, _>>()?)
            }
            NIL => Term::list(Vec::new()),
            STRING => {
                let length = self.u16()?;
                let items = self
                    .take(length)?
                    .iter()
                    .map(|&byte| Term::int(i64::from(byte)))
                    .collect();
                Term::list(items)
            }
            LIST => {
                let length = self.u32()?;
                let items = (0..length)
                    .map(|_| self.term())
                    .collect::<Result<Vec<_>, _>>()?;
                let tail = match self.term()? {
                    Term::List {
                        items: rest,
                        tail: None,
                    } if rest.is_empty() => None,
                    other => Some(Box::new(other)),
                };
                Term::List { items, tail }
            }
            MAP => {
                let arity = self.u32()?;
                let mut entries = Vec::with_capacity(arity);
                for _ in 0..arity {
                    entries.push((self.term()?, self.term()?));
                }
                Term::Map(entries)
            }
            _ => {
                return Err(DecodeError {
                    offset: self.offset - 1,
                    reason: "unsupported tag",
                });
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Bytes from :erlang.term_to_binary(term, [:deterministic]) with pinned
    // Elixir 1.20.5 on OTP 28.
    #[test]
    fn matches_term_to_binary_for_each_kind() {
        let cases: Vec<(Term, Vec<u8>)> = vec![
            (Term::atom("ok"), vec![131, 119, 2, b'o', b'k']),
            (Term::int(7), vec![131, 97, 7]),
            (Term::int(-1), vec![131, 98, 255, 255, 255, 255]),
            (Term::int(1 << 31), vec![131, 110, 4, 0, 0, 0, 0, 128]),
            (Term::Float(1.5), vec![131, 70, 63, 248, 0, 0, 0, 0, 0, 0]),
            (Term::binary("hi"), vec![131, 109, 0, 0, 0, 2, b'h', b'i']),
            (Term::list(vec![]), vec![131, 106]),
            (
                Term::list(vec![Term::int(1), Term::int(2)]),
                vec![131, 107, 0, 2, 1, 2],
            ),
            (
                Term::list(vec![Term::atom("a")]),
                vec![131, 108, 0, 0, 0, 1, 119, 1, b'a', 106],
            ),
            (
                Term::List {
                    items: vec![Term::int(1)],
                    tail: Some(Box::new(Term::int(2))),
                },
                vec![131, 108, 0, 0, 0, 1, 97, 1, 97, 2],
            ),
            (Term::tuple(vec![]), vec![131, 104, 0]),
        ];
        for (term, bytes) in cases {
            assert_eq!(encode(&term), bytes, "{term:?}");
            assert_eq!(decode(&bytes), Ok(term));
        }
    }

    #[test]
    fn rejects_trailing_and_truncated_input() {
        assert_eq!(
            decode(&[131, 97, 1, 0]).unwrap_err().reason,
            "trailing bytes"
        );
        assert_eq!(
            decode(&[131, 109, 0, 0, 0, 5, 1]).unwrap_err().reason,
            "truncated"
        );
    }
}
