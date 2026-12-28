//! The values the evaluator computes: Erlang's terms, and the functions
//! code makes as it runs.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use exnative_syntax::term::{Integer, Term};

use crate::bigint::Big;
use crate::bits::Bits;
use crate::order;

/// A variable as expansion numbers it: its name and version.
pub type Var = (String, i64);

/// The variables bound so far, each to its value.
pub type Bindings = BTreeMap<Var, Value>;

/// Local to the evaluator. References cannot be escaped into module
/// attributes, serialized as terms or reconstructed from an integer.
#[derive(Debug)]
pub struct Reference {
    pub(crate) identity: u64,
    pub kind: Pattern,
}

#[derive(Debug)]
pub enum Pattern {
    Binary(crate::binary_pattern::Pattern),
    Regex(Rc<dyn crate::Host>),
}

/// A value: a term, or a function.
#[derive(Clone, Debug)]
pub enum Value {
    Atom(String),
    /// An integer that fits 64 bits.
    Int(i64),
    /// An integer that does not: never one that fits.
    Big(Big),
    Float(f64),
    Binary(Vec<u8>),
    /// A bitstring whose length is not a whole number of bytes: never one
    /// that is.
    Bits(Bits),
    /// A list; `tail` is `None` for a proper list.
    List {
        items: Vec<Value>,
        tail: Option<Box<Value>>,
    },
    Tuple(Vec<Value>),
    /// A map's entries, sorted by key in term order, no two keys exactly
    /// equal.
    Map(Vec<(Value, Value)>),
    PatternRef(Rc<Reference>),
    Fun(Rc<Fun>),
}

/// A function made as code runs.
#[derive(Debug)]
pub enum Fun {
    /// An anonymous function: its `->` clauses, the bindings it saw and
    /// the module whose code made it.
    Closure {
        clauses: Vec<Term>,
        arity: usize,
        bindings: Bindings,
        module: String,
    },
    /// A function captured by name: `&function/arity`, local, which may
    /// be private, or `&Module.function/arity`, which must be public.
    Named {
        module: String,
        function: String,
        arity: usize,
        local: bool,
    },
}

impl Fun {
    pub fn arity(&self) -> usize {
        match self {
            Fun::Closure { arity, .. } | Fun::Named { arity, .. } => *arity,
        }
    }
}

impl Value {
    pub fn pattern_ref(kind: Pattern) -> crate::Evaluated<Self> {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        let Ok(identity) =
            NEXT_ID.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
        else {
            return crate::error(Self::atom("system_limit"));
        };
        Ok(Self::PatternRef(Rc::new(Reference { identity, kind })))
    }

    pub fn atom(name: &str) -> Self {
        Value::Atom(name.to_owned())
    }

    pub fn boolean(value: bool) -> Self {
        Value::atom(if value { "true" } else { "false" })
    }

    pub fn nil() -> Self {
        Value::atom("nil")
    }

    pub fn list(items: Vec<Value>) -> Self {
        Value::List { items, tail: None }
    }

    /// Erlang charlists contain Unicode code points, including for atom names.
    pub(crate) fn charlist(text: &str) -> Self {
        Self::list(text.chars().map(|ch| Self::Int(ch as i64)).collect())
    }

    pub fn tuple(items: Vec<Value>) -> Self {
        Value::Tuple(items)
    }

    /// A map of `entries`, sorted, a later key replacing an earlier one
    /// exactly equal to it.
    pub fn map(entries: Vec<(Value, Value)>) -> Self {
        let mut map = Vec::with_capacity(entries.len());
        for (key, value) in entries {
            put(&mut map, key, value);
        }
        Value::Map(map)
    }

    /// A bitstring: `Binary` when its length is a whole number of bytes.
    pub fn bitstring(bits: Bits) -> Self {
        if bits.len() % 8 == 0 {
            Value::Binary(bits.into_parts().0)
        } else {
            Value::Bits(bits)
        }
    }

    /// This bitstring's bits, or `None` for what is not a bitstring.
    pub fn as_bits(&self) -> Option<Bits> {
        match self {
            Value::Binary(bytes) => Some(Bits::from_bytes(bytes.clone())),
            Value::Bits(bits) => Some(bits.clone()),
            _ => None,
        }
    }

    /// An integer of any size: `Int` when it fits 64 bits.
    pub fn integer(value: Big) -> Self {
        match value.to_i64() {
            Some(small) => Value::Int(small),
            None => Value::Big(value),
        }
    }

    /// This integer, of any size, or `None` for what is not an integer.
    pub fn as_big(&self) -> Option<Big> {
        match self {
            Value::Int(value) => Some(Big::from_i64(*value)),
            Value::Big(value) => Some(value.clone()),
            _ => None,
        }
    }

    /// Whether this is `true` or `false`, and which.
    pub fn as_boolean(&self) -> Option<bool> {
        match self {
            Value::Atom(name) if name == "true" => Some(true),
            Value::Atom(name) if name == "false" => Some(false),
            _ => None,
        }
    }

    /// Elixir's truthiness: anything but `nil` and `false`.
    pub fn is_truthy(&self) -> bool {
        !matches!(self, Value::Atom(name) if name == "nil" || name == "false")
    }

    /// The term this value is, or `None` when it holds a function or reference.
    pub fn to_term(&self) -> Option<Term> {
        Some(match self {
            Value::Atom(name) => Term::Atom(name.clone()),
            Value::Int(value) => Term::Integer(Integer::Small(*value)),
            Value::Big(value) => {
                let (negative, magnitude) = value.to_le_bytes();
                Term::Integer(Integer::from_magnitude(negative, magnitude))
            }
            Value::Float(value) => Term::Float(*value),
            Value::Binary(bytes) => Term::Binary(bytes.clone()),
            Value::Bits(bits) => {
                let (bytes, len) = bits.clone().into_parts();
                Term::BitBinary {
                    bytes,
                    bits: (len % 8) as u8,
                }
            }
            Value::List { items, tail } => Term::List {
                items: items.iter().map(Value::to_term).collect::<Option<_>>()?,
                tail: match tail {
                    Some(tail) => Some(Box::new(tail.to_term()?)),
                    None => None,
                },
            },
            Value::Tuple(items) => {
                Term::Tuple(items.iter().map(Value::to_term).collect::<Option<_>>()?)
            }
            Value::Map(entries) => Term::Map(
                entries
                    .iter()
                    .map(|(key, value)| Some((key.to_term()?, value.to_term()?)))
                    .collect::<Option<_>>()?,
            ),
            Value::Fun(_) | Value::PatternRef(_) => return None,
        })
    }

    /// The value a literal term is.
    pub fn from_term(term: &Term) -> Option<Value> {
        Some(match term {
            Term::Atom(name) => Value::Atom(name.clone()),
            Term::Integer(Integer::Small(value)) => Value::Int(*value),
            Term::Integer(Integer::Big {
                negative,
                magnitude,
            }) => Value::integer(Big::from_le_bytes(*negative, magnitude)),
            Term::BitBinary { bytes, bits } => {
                let len = bytes.len().saturating_sub(1) * 8 + usize::from(*bits);
                Value::bitstring(Bits::from_parts(bytes.clone(), len))
            }
            Term::Float(value) => Value::Float(*value),
            Term::Binary(bytes) => Value::Binary(bytes.clone()),
            Term::List { items, tail } => {
                let items = items.iter().map(Value::from_term).collect::<Option<_>>()?;
                match tail {
                    Some(tail) => cons(items, Value::from_term(tail)?),
                    None => Value::list(items),
                }
            }
            Term::Tuple(items) => {
                Value::Tuple(items.iter().map(Value::from_term).collect::<Option<_>>()?)
            }
            Term::Map(entries) => Value::map(
                entries
                    .iter()
                    .map(|(key, value)| Some((Value::from_term(key)?, Value::from_term(value)?)))
                    .collect::<Option<_>>()?,
            ),
        })
    }
}

/// A single entry has only one possible traversal order. For larger
/// maps we accept at most 32 keys without atoms or floats. Erlang orders
/// atoms by when they were made and every integer before every float,
/// and a larger map by hash. Why not, when it does not.
pub fn in_term_order(entries: &[(Value, Value)]) -> Result<(), &'static str> {
    if entries.len() > 32 {
        return Err("a map of more than 32 keys, which Erlang orders by hash");
    }
    if entries.len() > 1 && entries.iter().any(|(key, _)| holds_atom_or_float(key)) {
        return Err(
            "a map whose keys hold atoms or floats, which Erlang orders apart from term order",
        );
    }
    Ok(())
}

fn holds_atom_or_float(value: &Value) -> bool {
    match value {
        Value::Atom(_) | Value::Float(_) | Value::Fun(_) | Value::PatternRef(_) => true,
        Value::Int(_) | Value::Big(_) | Value::Binary(_) | Value::Bits(_) => false,
        Value::Tuple(items) => items.iter().any(holds_atom_or_float),
        Value::List { items, tail } => {
            items.iter().any(holds_atom_or_float)
                || tail.as_deref().is_some_and(holds_atom_or_float)
        }
        Value::Map(entries) => entries
            .iter()
            .any(|(key, value)| holds_atom_or_float(key) || holds_atom_or_float(value)),
    }
}

/// `[heads | tail]`: a tail that is a list continues it, so a list is
/// never kept as a tail.
pub fn cons(mut heads: Vec<Value>, tail: Value) -> Value {
    match tail {
        Value::List { items, tail } => {
            heads.extend(items);
            Value::List { items: heads, tail }
        }
        other if heads.is_empty() => other,
        other => Value::List {
            items: heads,
            tail: Some(Box::new(other)),
        },
    }
}

/// Puts `key` in a sorted map, replacing the value of a key exactly equal
/// to it.
pub fn put(map: &mut Vec<(Value, Value)>, key: Value, value: Value) {
    match map.binary_search_by(|(existing, _)| order::compare_exact(existing, &key)) {
        Ok(at) => map[at].1 = value,
        Err(at) => map.insert(at, (key, value)),
    }
}

/// The value of the key exactly equal to `key` in a sorted map.
pub fn get<'m>(map: &'m [(Value, Value)], key: &Value) -> Option<&'m Value> {
    map.binary_search_by(|(existing, _)| order::compare_exact(existing, key))
        .ok()
        .map(|at| &map[at].1)
}
