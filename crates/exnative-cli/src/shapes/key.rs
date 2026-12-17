//! Canonical forms for interning, deterministic traversal and convergence.
//! A key preserves all atom facts. It cannot answer whether two values
//! may coincide, or whether their Rust representations are interchangeable.
use super::{ListFacts, Shape, ShapeLayout, Type};
use crate::analysis::AtomSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) enum TypeKey {
    Binary,
    Bitstring,
    BinaryList,
    Atom(AtomSet),
    Integer,
    Float,
    Shape(usize),
}

impl Type {
    pub(crate) fn canonical_key(self) -> TypeKey {
        match self {
            Type::Binary => TypeKey::Binary,
            Type::Bitstring => TypeKey::Bitstring,
            Type::BinaryList => TypeKey::BinaryList,
            Type::Atom(set) => TypeKey::Atom(set),
            Type::Integer => TypeKey::Integer,
            Type::Float => TypeKey::Float,
            Type::Shape(id) => TypeKey::Shape(id),
        }
    }
}

impl TypeKey {
    pub(crate) fn ty(self) -> Type {
        match self {
            Self::Binary => Type::Binary,
            Self::Bitstring => Type::Bitstring,
            Self::BinaryList => Type::BinaryList,
            Self::Atom(set) => Type::Atom(set),
            Self::Integer => Type::Integer,
            Self::Float => Type::Float,
            Self::Shape(id) => Type::Shape(id),
        }
    }
}

impl ShapeLayout {
    pub(super) fn canonical_key(&self) -> ShapeLayout<TypeKey> {
        let Self {
            shape,
            first_tuple_atom,
            tuple_tags,
            io_scan_callback,
            recursive_map,
            iso_inspection,
            distinct_float_keys,
        } = self;
        ShapeLayout {
            shape: shape.canonical_key(),
            first_tuple_atom: first_tuple_atom.clone(),
            tuple_tags: tuple_tags.clone(),
            io_scan_callback: io_scan_callback.clone(),
            recursive_map: recursive_map.clone(),
            iso_inspection: *iso_inspection,
            distinct_float_keys: *distinct_float_keys,
        }
    }
}

impl Shape {
    fn canonical_key(&self) -> Shape<TypeKey> {
        let keys = |types: &[Type]| types.iter().map(|ty| ty.canonical_key()).collect();
        match self {
            Self::Union(types) => Shape::Union(keys(types)),
            Self::Tuple(types) => Shape::Tuple(keys(types)),
            Self::List(item) => Shape::List(item.map(Type::canonical_key)),
            Self::RecursiveList(item) => Shape::RecursiveList(item.canonical_key()),
            Self::ImproperCons { head, tail } => Shape::ImproperCons {
                head: head.canonical_key(),
                tail: tail.canonical_key(),
            },
            Self::ImproperList { item, terminal } => Shape::ImproperList {
                item: item.canonical_key(),
                terminal: terminal.canonical_key(),
            },
            Self::ListPrefix {
                element,
                facts: ListFacts { head, rest },
            } => Shape::ListPrefix {
                element: element.canonical_key(),
                facts: ListFacts {
                    head: keys(head),
                    rest: rest.map(Type::canonical_key),
                },
            },
            Self::Map(fields, known) => Shape::Map(
                fields.map(|(k, v)| (k.canonical_key(), v.canonical_key())),
                known.as_ref().map(|entries| {
                    entries
                        .iter()
                        .map(|(k, v)| (k.clone(), v.canonical_key()))
                        .collect()
                }),
            ),
            Self::Function { id, remote } => Shape::Function {
                id: id.clone(),
                remote: *remote,
            },
            Self::Closure {
                id,
                captures,
                captures_after_arguments,
                literal_captures,
            } => Shape::Closure {
                id: id.clone(),
                captures: keys(captures),
                captures_after_arguments: *captures_after_arguments,
                literal_captures: literal_captures.clone(),
            },
            Self::RegexProgram => Shape::RegexProgram,
            Self::BinaryPatternReference => Shape::BinaryPatternReference,
            Self::ActorPid => Shape::ActorPid,
            Self::ActorReference => Shape::ActorReference,
            Self::TcpSocket => Shape::TcpSocket,
            Self::RawFile { binary } => Shape::RawFile { binary: *binary },
            Self::UdpSocket => Shape::UdpSocket,
            Self::ForeignHandle(name) => Shape::ForeignHandle(name.clone()),
            Self::StreamIterate { initial, next } => Shape::StreamIterate {
                initial: initial.canonical_key(),
                next: next.canonical_key(),
            },
            Self::StreamUnfold { initial, next } => Shape::StreamUnfold {
                initial: initial.canonical_key(),
                next: next.canonical_key(),
            },
            Self::StreamResource { start, next, after } => Shape::StreamResource {
                start: start.canonical_key(),
                next: next.canonical_key(),
                after: after.canonical_key(),
            },
            Self::Struct {
                module,
                fields,
                declaration_order,
            } => Shape::Struct {
                module: module.clone(),
                fields: fields
                    .iter()
                    .map(|(name, ty)| (name.clone(), ty.canonical_key()))
                    .collect(),
                declaration_order: declaration_order.clone(),
            },
        }
    }
}
