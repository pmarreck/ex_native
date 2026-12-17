//! Identity of the Rust storage for a type. The mapping is deliberately
//! exhaustive. Atom knowledge is semantic, never part of a Rust layout.
use super::{Shape, Shapes, Type};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Repr {
    Binary,
    Bitstring,
    BinaryList,
    Atom,
    Integer,
    Float,
    Shape(usize),
}

impl Shapes {
    pub(crate) fn repr(&self, ty: Type) -> Repr {
        match ty {
            Type::Binary => Repr::Binary,
            Type::Bitstring => Repr::Bitstring,
            Type::BinaryList => Repr::BinaryList,
            Type::Atom(_) => Repr::Atom,
            Type::Integer => Repr::Integer,
            Type::Float => Repr::Float,
            Type::Shape(index) => Repr::Shape(index),
        }
    }

    pub(crate) fn same_repr(&self, left: Type, right: Type) -> bool {
        self.repr(left) == self.repr(right)
    }

    pub(crate) fn contains_repr(&self, layouts: &[Type], ty: Type) -> bool {
        layouts.iter().any(|&layout| self.same_repr(layout, ty))
    }
}

impl Repr {
    pub(crate) fn shape(self, shapes: &Shapes) -> Option<&Shape> {
        match self {
            Self::Shape(index) => shapes.get(Type::Shape(index)),
            _ => None,
        }
    }
}
