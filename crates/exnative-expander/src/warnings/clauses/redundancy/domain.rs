//! A pattern's upper type and whether every member matches. A literal
//! integer has type integer(), but cannot cover another integer clause.
use super::{Term, atom, list, meta, triple};
use crate::quoted::{inspect_atom, inspect_key};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Domain {
    Any,
    Atom(String),
    Atoms,
    Classes,
    Integer,
    Float,
    Number,
    Binary,
    Empty,
    Cons,
    Tuple(Vec<Self>),
    Map(BTreeMap<String, Self>),
}

use Domain::*;

impl Domain {
    pub(super) fn covers(&self, other: &Self) -> bool {
        match (self, other) {
            (Any, _) | (Atoms, Atom(_) | Classes) | (Number, Float | Integer) => true,
            (Classes, Atom(name)) => matches!(name.as_str(), "exit" | "throw" | "error"),
            (Tuple(left), Tuple(right)) => left.len() == right.len() && covers(left, right),
            (Map(left), Map(right)) => left
                .iter()
                .all(|(key, field)| right.get(key).is_some_and(|next| field.covers(next))),
            _ => self == other,
        }
    }

    pub(super) fn describe(&self) -> Option<String> {
        Some(match self {
            Any => "term()".into(),
            Atom(name) => inspect_atom(name)?,
            Atoms => "atom()".into(),
            Classes => ":error or :exit or :throw".into(),
            Integer => "integer()".into(),
            Float => "float()".into(),
            Number => "float() or integer()".into(),
            Binary => "binary()".into(),
            Empty => "empty_list()".into(),
            Cons => "non_empty_list(term(), term())".into(),
            Tuple(fields) => format!("{{{}}}", describe(fields)?),
            Map(fields) => {
                let mut result = "%{...".to_string();
                for (key, field) in fields {
                    result.push_str(&format!(", {} {}", inspect_key(key)?, field.describe()?));
                }
                result.push('}');
                result
            }
        })
    }

    pub(super) fn argument(&self) -> Option<String> {
        if *self == Any {
            return Some("dynamic()".into());
        }
        let plain = self.describe()?;
        Some(if self.dynamic() {
            format!("dynamic({plain})")
        } else {
            plain
        })
    }

    fn dynamic(&self) -> bool {
        match self {
            Any | Cons | Atoms => true,
            Tuple(fields) => fields.iter().any(Self::dynamic),
            Map(fields) => fields.values().any(Self::dynamic),
            _ => false,
        }
    }
}

pub(super) fn covers(left: &[Domain], right: &[Domain]) -> bool {
    left.iter().zip(right).all(|(a, b)| a.covers(b))
}

pub(super) fn describe(fields: &[Domain]) -> Option<String> {
    Some(
        fields
            .iter()
            .map(Domain::describe)
            .collect::<Option<Vec<_>>>()?
            .join(", "),
    )
}

#[derive(Default)]
pub(super) struct Pattern {
    // A repeated variable restricts equality, which its type alone
    // cannot prove. Include it as a target, never as covering evidence.
    versions: std::collections::BTreeSet<i64>,
    pub(super) restricted: bool,
}

impl Pattern {
    pub(super) fn read(&mut self, term: &Term) -> Option<Domain> {
        match term {
            Term::Atom(name) => Some(Atom(name.clone())),
            Term::Integer(_) | Term::Float(_) | Term::Binary(_) => {
                self.restricted = true;
                Some(match term {
                    Term::Integer(_) => Integer,
                    Term::Float(_) => Float,
                    _ => Binary,
                })
            }
            Term::Tuple(fields) if fields.len() == 2 => self.tuple(fields),
            Term::List { items, tail: None } if items.is_empty() => Some(Empty),
            Term::List { items, tail: None } => {
                let [item] = items.as_slice() else {
                    return None;
                };
                let (bar, _, args) = triple(item)?;
                let [head, tail] = list(args)? else {
                    return None;
                };
                (atom(bar)? == "|" && self.read(head)? == Any && self.read(tail)? == Any)
                    .then_some(Cons)
            }
            Term::Tuple(_) => {
                let (name, at, args) = triple(term)?;
                let name = atom(name)?;
                if atom(args).is_some() {
                    if name != "_" {
                        self.restricted |= !self
                            .versions
                            .insert(super::small(meta::get(at, "version"))?);
                    }
                    return Some(Any);
                }
                let items = list(args)?;
                match name {
                    "{}" => self.tuple(items),
                    "%{}" => {
                        let mut fields = BTreeMap::new();
                        for item in items {
                            let Term::Tuple(pair) = item else { return None };
                            let [key, value] = pair.as_slice() else {
                                return None;
                            };
                            if fields
                                .insert(atom(key)?.to_owned(), self.read(value)?)
                                .is_some()
                            {
                                return None;
                            }
                        }
                        Some(Map(fields))
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn tuple(&mut self, fields: &[Term]) -> Option<Domain> {
        Some(Tuple(
            fields.iter().map(|f| self.read(f)).collect::<Option<_>>()?,
        ))
    }
}
