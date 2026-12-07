//! Erlang terms, the representation of Elixir's quoted expressions.
//!
//! The parser builds these terms directly, because macros receive quoted
//! expressions as ordinary data and compatibility means producing the same data.

/// An Erlang term as it appears in quoted Elixir code and its metadata.
#[derive(Clone, Debug, PartialEq)]
pub enum Term {
    Atom(String),
    Integer(Integer),
    Float(f64),
    Binary(Vec<u8>),
    /// A bitstring whose last byte holds `bits` significant bits (1 to 7).
    BitBinary {
        bytes: Vec<u8>,
        bits: u8,
    },
    /// A list; `tail` is `None` for a proper list.
    List {
        items: Vec<Term>,
        tail: Option<Box<Term>>,
    },
    Tuple(Vec<Term>),
    /// Map entries in the order they were decoded or built.
    Map(Vec<(Term, Term)>),
}

/// An integer of any size. Construct through `Integer::from_magnitude` or
/// `From<i64>` so that every value that fits an `i64` is `Small`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Integer {
    Small(i64),
    /// Magnitude bytes, least significant first, without trailing zeros.
    Big {
        negative: bool,
        magnitude: Vec<u8>,
    },
}

impl From<i64> for Integer {
    fn from(value: i64) -> Self {
        Self::Small(value)
    }
}

impl Integer {
    /// Normalizes a sign and little-endian magnitude.
    pub fn from_magnitude(negative: bool, mut magnitude: Vec<u8>) -> Self {
        while magnitude.last() == Some(&0) {
            magnitude.pop();
        }
        if magnitude.len() <= 8 {
            let mut bytes = [0u8; 8];
            bytes[..magnitude.len()].copy_from_slice(&magnitude);
            let value = u64::from_le_bytes(bytes);
            if negative && value <= i64::MAX as u64 + 1 {
                return Self::Small((value as i64).wrapping_neg());
            }
            if !negative && value <= i64::MAX as u64 {
                return Self::Small(value as i64);
            }
        }
        Self::Big {
            negative,
            magnitude,
        }
    }

    /// Sign and little-endian magnitude without trailing zero bytes.
    pub fn sign_and_magnitude(&self) -> (bool, Vec<u8>) {
        match self {
            Self::Small(value) => {
                let mut magnitude = value.unsigned_abs().to_le_bytes().to_vec();
                while magnitude.last() == Some(&0) {
                    magnitude.pop();
                }
                (*value < 0, magnitude)
            }
            Self::Big {
                negative,
                magnitude,
            } => (*negative, magnitude.clone()),
        }
    }
}

impl Term {
    pub fn atom(name: &str) -> Self {
        Self::Atom(name.to_owned())
    }

    pub fn int(value: i64) -> Self {
        Self::Integer(Integer::Small(value))
    }

    pub fn binary(text: &str) -> Self {
        Self::Binary(text.as_bytes().to_vec())
    }

    pub fn list(items: Vec<Term>) -> Self {
        Self::List { items, tail: None }
    }

    pub fn tuple(items: Vec<Term>) -> Self {
        Self::Tuple(items)
    }

    /// A keyword list: a proper list of `{atom, value}` pairs.
    pub fn keywords(pairs: Vec<(&str, Term)>) -> Self {
        Self::list(
            pairs
                .into_iter()
                .map(|(key, value)| Self::tuple(vec![Self::atom(key), value]))
                .collect(),
        )
    }

    /// A three-element quoted call or variable: `{name, meta, args}`.
    pub fn call(name: Term, meta: Term, args: Term) -> Self {
        Self::tuple(vec![name, meta, args])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magnitudes_that_fit_an_i64_are_small() {
        assert_eq!(
            Integer::from_magnitude(false, vec![1, 0, 0]),
            Integer::Small(1)
        );
        assert_eq!(
            Integer::from_magnitude(true, vec![0, 0, 0, 0, 0, 0, 0, 0x80]),
            Integer::Small(i64::MIN)
        );
        assert!(matches!(
            Integer::from_magnitude(false, vec![0, 0, 0, 0, 0, 0, 0, 0x80]),
            Integer::Big { .. }
        ));
    }

    #[test]
    fn sign_and_magnitude_round_trips() {
        for value in [0, 1, -1, 255, 256, -65536, i64::MAX, i64::MIN] {
            let (negative, magnitude) = Integer::Small(value).sign_and_magnitude();
            assert_eq!(
                Integer::from_magnitude(negative, magnitude),
                Integer::Small(value)
            );
        }
    }
}
