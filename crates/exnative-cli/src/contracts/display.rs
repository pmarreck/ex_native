use super::{Shape, Shapes, SpecType, Type};
use std::fmt;

impl fmt::Display for SpecType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Any => f.write_str("term()"),
            Self::Atom => f.write_str("atom()"),
            #[cfg(feature = "independent")]
            Self::LiteralAtom { name } => match exnative_syntax::quoted_atoms::inspect_atom(name) {
                Some(atom) => f.write_str(&atom),
                None => write!(f, ":{name:?}"),
            },
            Self::Pid => f.write_str("pid()"),
            Self::Reference => f.write_str("reference()"),
            Self::Binary => f.write_str("binary()"),
            Self::Float => f.write_str("float()"),
            Self::Integer => f.write_str("integer()"),
            Self::NonNegInteger => f.write_str("non_neg_integer()"),
            Self::PosInteger => f.write_str("pos_integer()"),
            Self::NegInteger => f.write_str("neg_integer()"),
            Self::Number => f.write_str("number()"),
            Self::NoReturn => f.write_str("no_return()"),
            Self::AnyMap => f.write_str("map()"),
            Self::EmptyMap => f.write_str("%{}"),
            Self::Map { key, value } => write!(f, "%{{optional({key}) => {value}}}"),
            Self::List { element } => write!(f, "[{element}]"),
            Self::Tuple { fields } => write!(f, "{{{}}}", join_specs(fields, ", ")),
            Self::Union { members } => f.write_str(&join_specs(members, " | ")),
            Self::Unsupported { description } => f.write_str(description),
        }
    }
}

fn join_specs(types: &[SpecType], separator: &str) -> String {
    types
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(separator)
}

pub(super) fn native_name(ty: Type, shapes: &Shapes) -> &'static str {
    match ty {
        Type::Atom(_) => "atom()",
        Type::Binary => "binary()",
        Type::Bitstring => "bitstring()",
        Type::BinaryList => "[binary()]",
        Type::Float => "float()",
        Type::Integer => "integer()",
        Type::Shape(_) => match shapes.get(ty).expect("interned native type") {
            Shape::List(_) | Shape::ListPrefix { .. } => "a proper list",
            Shape::RecursiveList(_) => "a recursive proper list",
            Shape::ImproperCons { .. } => "an improper list",
            Shape::Tuple(_) => "a fixed-shape tuple",
            Shape::ImproperList { .. } => "an improper list",
            Shape::Map(..) => "a typed map",
            Shape::Struct { .. } => "a struct",
            Shape::Function { .. } => "a named function capture",
            Shape::Closure { .. } => "an anonymous function",
            Shape::RegexProgram => "a compiled regex pattern",
            Shape::BinaryPatternReference => "a compiled binary pattern reference",
            Shape::ActorPid => "a local actor PID",
            Shape::ActorReference => "a local actor reference",
            Shape::TcpSocket => "a local TCP socket",
            Shape::RawFile { .. } => "a local raw file descriptor",
            Shape::UdpSocket => "a local UDP socket",
            Shape::ForeignHandle(_) => "a scoped C handle",
            Shape::StreamIterate { .. }
            | Shape::StreamUnfold { .. }
            | Shape::StreamResource { .. } => "a lazy stream",
            Shape::Union(_) => "a finite union",
        },
    }
}
