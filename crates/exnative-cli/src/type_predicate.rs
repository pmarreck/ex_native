use crate::analysis::Type;
use crate::shapes::{Shape, Shapes};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TypePredicate {
    Atom,
    Binary,
    Bitstring,
    Boolean,
    Float,
    Function,
    Integer,
    List,
    Map,
    Number,
    Pid,
    Port,
    Reference,
    Tuple,
}

impl TypePredicate {
    pub fn from_call(name: &str) -> Option<Self> {
        match name {
            "is_atom" => Some(Self::Atom),
            "is_binary" => Some(Self::Binary),
            "is_bitstring" => Some(Self::Bitstring),
            "is_boolean" => Some(Self::Boolean),
            "is_float" => Some(Self::Float),
            "is_function" => Some(Self::Function),
            "is_integer" => Some(Self::Integer),
            "is_list" => Some(Self::List),
            "is_map" => Some(Self::Map),
            "is_number" => Some(Self::Number),
            "is_pid" => Some(Self::Pid),
            "is_port" => Some(Self::Port),
            "is_reference" => Some(Self::Reference),
            "is_tuple" => Some(Self::Tuple),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Atom => "Kernel.is_atom/1",
            Self::Binary => "Kernel.is_binary/1",
            Self::Bitstring => "Kernel.is_bitstring/1",
            Self::Boolean => "Kernel.is_boolean/1",
            Self::Float => "Kernel.is_float/1",
            Self::Function => "Kernel.is_function/1",
            Self::Integer => "Kernel.is_integer/1",
            Self::List => "Kernel.is_list/1",
            Self::Map => "Kernel.is_map/1",
            Self::Number => "Kernel.is_number/1",
            Self::Pid => "Kernel.is_pid/1",
            Self::Port => "Kernel.is_port/1",
            Self::Reference => "Kernel.is_reference/1",
            Self::Tuple => "Kernel.is_tuple/1",
        }
    }

    pub fn result_for(self, ty: Type, shapes: &Shapes) -> Option<bool> {
        let result = match self {
            Self::Atom => ty == Type::Atom,
            Self::Binary => ty == Type::Binary,
            Self::Bitstring => matches!(ty, Type::Binary | Type::Bitstring),
            Self::Boolean if ty == Type::Atom => return None,
            Self::Boolean => false,
            Self::Float => ty == Type::Float,
            Self::Function => matches!(
                shapes.get(ty),
                Some(
                    Shape::Function { .. }
                        | Shape::Closure { .. }
                        | Shape::StreamIterate { .. }
                        | Shape::StreamUnfold { .. }
                        | Shape::StreamResource { .. }
                )
            ),
            Self::Integer => ty == Type::Integer,
            Self::List => shapes.is_elixir_list(ty),
            Self::Map => matches!(shapes.get(ty), Some(Shape::Map(..) | Shape::Struct { .. })),
            Self::Number => matches!(ty, Type::Integer | Type::Float),
            Self::Pid => matches!(shapes.get(ty), Some(Shape::ActorPid)),
            Self::Port => matches!(shapes.get(ty), Some(Shape::TcpSocket | Shape::UdpSocket)),
            Self::Reference => matches!(
                shapes.get(ty),
                Some(Shape::ActorReference | Shape::BinaryPatternReference)
            ),
            Self::Tuple => matches!(shapes.get(ty), Some(Shape::Tuple(_) | Shape::RegexProgram)),
        };
        Some(result)
    }
}
