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
    Shape(super::ShapeId),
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
            start_targets,
            io_scan_callback,
            configured_fields,
            recursive_map,
            iso_inspection,
            distinct_float_keys,
            no_struct_tag,
            partial_fields,
            ipv6_socket,
        } = self;
        ShapeLayout {
            shape: shape.project(Type::canonical_key),
            first_tuple_atom: first_tuple_atom.clone(),
            tuple_tags: tuple_tags.clone(),
            start_targets: start_targets.clone(),
            io_scan_callback: io_scan_callback.clone(),
            configured_fields: configured_fields.clone(),
            recursive_map: recursive_map.clone(),
            iso_inspection: *iso_inspection,
            distinct_float_keys: *distinct_float_keys,
            no_struct_tag: *no_struct_tag,
            partial_fields: *partial_fields,
            ipv6_socket: *ipv6_socket,
        }
    }
}

impl Shape {
    pub(super) fn project<K>(&self, mut field: impl FnMut(Type) -> K) -> Shape<K> {
        fn keys<K>(types: &[Type], field: &mut impl FnMut(Type) -> K) -> Vec<K> {
            types.iter().copied().map(field).collect()
        }
        match self {
            Self::Union(types) => Shape::Union(keys(types, &mut field)),
            Self::Tuple(types) => Shape::Tuple(keys(types, &mut field)),
            Self::List(item) => Shape::List(item.map(field)),
            Self::RecursiveList(item) => Shape::RecursiveList(field(*item)),
            Self::ImproperCons { head, tail } => Shape::ImproperCons {
                head: field(*head),
                tail: field(*tail),
            },
            Self::ImproperList { item, terminal } => Shape::ImproperList {
                item: field(*item),
                terminal: field(*terminal),
            },
            Self::ListPrefix {
                element,
                facts: ListFacts { head, rest },
            } => Shape::ListPrefix {
                element: field(*element),
                facts: ListFacts {
                    head: keys(head, &mut field),
                    rest: rest.map(field),
                },
            },
            Self::Map(fields, known) => Shape::Map(
                fields.map(|(k, v)| (field(k), field(v))),
                known.as_ref().map(|entries| {
                    entries
                        .iter()
                        .map(|(k, v)| (k.clone(), field(*v)))
                        .collect()
                }),
            ),
            Self::Function {
                id,
                remote,
                module_atom,
            } => Shape::Function {
                id: id.clone(),
                remote: *remote,
                module_atom: module_atom.clone(),
            },
            Self::Closure {
                id,
                captures,
                captures_after_arguments,
                literal_captures,
            } => Shape::Closure {
                id: id.clone(),
                captures: keys(captures, &mut field),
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
                initial: field(*initial),
                next: field(*next),
            },
            Self::StreamUnfold { initial, next } => Shape::StreamUnfold {
                initial: field(*initial),
                next: field(*next),
            },
            Self::StreamResource { start, next, after } => Shape::StreamResource {
                start: field(*start),
                next: field(*next),
                after: field(*after),
            },
            Self::Struct {
                module,
                fields,
                declaration_order,
            } => Shape::Struct {
                module: module.clone(),
                fields: fields
                    .iter()
                    .map(|(name, ty)| (name.clone(), field(*ty)))
                    .collect(),
                declaration_order: declaration_order.clone(),
            },
        }
    }
}
