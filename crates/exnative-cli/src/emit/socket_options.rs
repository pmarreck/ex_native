use super::{Active, FunctionId, GivenOption, Mapping, OptionLiteral, PacketType, Representation};
use super::{Shape, SocketOption, SocketOptionsCall, Type, UNSUPPORTED_PACKET_TYPES};
use super::{decode_packet, expression, inet, integer_option, references};
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub(super) fn emit<'a>(
    expression_type: Type,
    call: &'a SocketOptionsCall,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let shapes = representation.shapes;
    rust.push_str("{ ");
    for (index, argument) in call.args.iter().enumerate() {
        write!(rust, "let _inet_arg{index} = ").unwrap();
        expression(argument, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
    let (operation, success) = if let Some(found) = &call.found {
        let names = call.options.as_ref().map(|options| {
            let names = options.iter().map(|option| name(*option));
            format!("&[{}]", names.collect::<Vec<_>>().join(", "))
        });
        let names = names.map_or("None".into(), |names| format!("Some({names})"));
        let pair = |value: &str, ty| {
            let pair = format!("ExnShared::new((_name, {value}))");
            shapes.convert(&pair, ty, found.item)
        };
        // The call can find only values of the types that it asks for.
        let mut arms = String::new();
        if let Some(ty) = found.integer {
            let number = pair(&inet::integer("_number", representation), ty);
            write!(
                arms,
                "socket_runtime::OptionValue::Active(socket_runtime::Active::Count(_number)) => {number}, \
                 socket_runtime::OptionValue::Size(_number) => {number}, \
                 socket_runtime::OptionValue::Unsigned(_number) => {number}, \
                 socket_runtime::OptionValue::Time(_number) if _number != -1 => {number}, "
            )
            .unwrap();
        }
        if let Some(ty) = found.linger {
            let seconds = inet::integer("_seconds", representation);
            let atom = "socket_runtime::OptionValue::Flag(_lingers).option_atom()";
            let value = format!("ExnShared::new(({atom}, {seconds}))");
            let linger = pair(&value, ty);
            write!(
                arms,
                "socket_runtime::OptionValue::Linger(_lingers, _seconds) => {linger}, "
            )
            .unwrap();
        }
        let atom = found
            .atom
            .map_or("unreachable!(\"validated option value\")".into(), |ty| {
                pair("_value.option_atom()", ty)
            });
        let list = format!(
            "List::from_values(_found.into_iter().map(|(_name, _value)| match _value {{ \
             {arms}_ => {atom} }}))"
        );
        let success = format!("ExnShared::new((\"ok\", {list}))");
        (
            on_socket(
                call,
                &format!("socket_runtime::get(_socket, {names})"),
                representation,
            ),
            shapes.convert(&success, found.success, expression_type),
        )
    } else {
        let options = match &call.options {
            Some(options) => options.as_slice(),
            None => &[],
        };
        let values = options.iter().enumerate().map(|(index, option)| {
            let index = index + 1;
            let value = value(
                *option,
                &format!("&_inet_arg{index}"),
                call.args[index].ty,
                representation,
            );
            format!("{value}.map(|_value| ({}, _value))", name(*option))
        });
        let options = if call.options.is_some() {
            format!("[{}]", values.collect::<Vec<_>>().join(", "))
        } else {
            "[None]".into()
        };
        (
            format!(
                "{{ let _options = {options}; {} }}",
                on_socket(
                    call,
                    "socket_runtime::set(_socket, _options)",
                    representation
                )
            ),
            shapes.convert("\"ok\"", Type::ATOM, expression_type),
        )
    };
    let error = "ExnShared::new((\"error\", _error))";
    let error = shapes.convert(error, call.error, expression_type);
    write!(
        rust,
        "match {operation} {{ Ok(_found) => {success}, Err(_error) => {error} }} }}"
    )
    .unwrap();
}

/// Binds the socket of the call, of whichever kind it is, for an operation.
fn on_socket(
    call: &SocketOptionsCall,
    operation: &str,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    references::variants(
        "&_inet_arg0",
        call.args[0].ty,
        "_found",
        shapes,
        |socket, _| format!("{{ let _socket = {socket}; {operation} }}"),
    )
}

/// The literal options of a call that makes a socket, as an argument.
pub(super) fn given(options: &[GivenOption]) -> String {
    let options = options.iter().map(|&(option, value)| {
        let value = match value {
            OptionLiteral::Active(active) => match active {
                Active::Count(count) => format!("Active(socket_runtime::Active::Count({count}))"),
                active => format!("Active(socket_runtime::Active::{active:?})"),
            },
            OptionLiteral::Flag(flag) => format!("Flag({flag})"),
            OptionLiteral::Time(time) => format!("Time({time})"),
            OptionLiteral::Size(size) => format!("Size({size})"),
            OptionLiteral::Linger(lingers, seconds) => format!("Linger({lingers}, {seconds})"),
            OptionLiteral::Packet(packet) => format!("Packet({})", decode_packet::framing(packet)),
        };
        format!("({}, socket_runtime::OptionValue::{value})", name(option))
    });
    format!("&[{}]", options.collect::<Vec<_>>().join(", "))
}

fn name(option: SocketOption) -> String {
    format!("socket_runtime::OptionName::{option:?}")
}

/// A referenced term as the value of an option, or None if OTP refuses it.
fn value(
    option: SocketOption,
    value: &str,
    ty: Type,
    representation: Representation<'_>,
) -> String {
    let some = |value: &str| format!("Some(socket_runtime::OptionValue::{value})");
    let none = "None::<socket_runtime::OptionValue>";
    let packet = |packet| some(&format!("Packet({})", decode_packet::framing(packet)));
    references::variants(value, ty, "_option", representation.shapes, |value, ty| {
        match option {
            // The compiler takes no other value than the one it has.
            SocketOption::Mode => some("Atom(\"binary\")"),
            SocketOption::Active if ty.is_integer() => {
                let count = integer_option(&format!("(*({value}))"), "i16", representation);
                format!(
                    "({count}).map(|_count| \
                     socket_runtime::OptionValue::Active(socket_runtime::Active::Count(_count)))"
                )
            }
            SocketOption::Active if ty.is_atom() => format!(
                "(match *({value}) {{ \"false\" => Some(socket_runtime::Active::Passive), \
                 \"true\" => Some(socket_runtime::Active::Always), \
                 \"once\" => Some(socket_runtime::Active::Once), \
                 _ => None }}).map(socket_runtime::OptionValue::Active)"
            ),
            SocketOption::SendTimeout | SocketOption::PacketSize if ty.is_integer() => {
                let is_negative = is_negative(value, representation);
                let bits = low_bits(value, representation);
                let kind = if option == SocketOption::PacketSize {
                    "Size"
                } else {
                    "Time"
                };
                format!("(!{is_negative}).then(|| socket_runtime::OptionValue::{kind}({bits}))")
            }
            SocketOption::Packet if ty.is_integer() => {
                let number = integer_option(&format!("(*({value}))"), "u8", representation);
                format!(
                    "(match {number} {{ Some(0) => {}, Some(_width @ (1 | 2 | 4)) => {}, _ => {none} }})",
                    packet(PacketType::Raw),
                    some("Packet(decode_packet_runtime::Framing::Length(_width))")
                )
            }
            SocketOption::Packet if ty.is_atom() => {
                let mut arms = String::new();
                for (names, message) in UNSUPPORTED_PACKET_TYPES {
                    let names = names.iter().map(|name| format!("{name:?}"));
                    write!(
                        arms,
                        "{} => return Err(RuntimeError::UnsupportedActorOption({message:?})), ",
                        names.collect::<Vec<_>>().join(" | ")
                    )
                    .unwrap();
                }
                format!(
                    "(match *({value}) {{ \"raw\" => {}, \"line\" => {}, {arms}_ => {none} }})",
                    packet(PacketType::Raw),
                    packet(PacketType::Line)
                )
            }
            SocketOption::SendTimeout if ty.is_atom() => format!(
                "if *({value}) == \"infinity\" {{ {} }} else {{ {none} }}",
                some("Time(-1)")
            ),
            SocketOption::SendBuffer
            | SocketOption::ReceiveBuffer
            | SocketOption::Buffer
            | SocketOption::LineDelimiter
                if ty.is_integer() =>
            {
                some(&format!("Size({})", low_bits(value, representation)))
            }
            SocketOption::Linger => {
                linger(value, ty, representation).map_or(none.into(), |linger| {
                    format!(
                        "{linger}.map(|(_lingers, _seconds)| \
                     socket_runtime::OptionValue::Linger(_lingers, _seconds))"
                    )
                })
            }
            SocketOption::NoDelay
            | SocketOption::KeepAlive
            | SocketOption::ReuseAddress
            | SocketOption::SendTimeoutClose
            | SocketOption::ExitOnClose
            | SocketOption::ShowReset
                if ty.is_atom() =>
            {
                format!("({}).map(socket_runtime::OptionValue::Flag)", flag(value))
            }
            _ => none.into(),
        }
    })
}

/// The two parts of a :linger value, or None if the term cannot be one.
fn linger(value: &str, ty: Type, representation: Representation<'_>) -> Option<String> {
    let shapes = representation.shapes;
    let Some(Shape::Tuple(parts)) = shapes.get(ty) else {
        return None;
    };
    let &[lingers, seconds] = parts.as_slice() else {
        return None;
    };
    let part = |index: usize, ty, is_valid: fn(Type) -> bool, read: &dyn Fn(&str) -> String| {
        references::variants(
            &format!("&({value}).{index}"),
            ty,
            "_part",
            shapes,
            |part, ty| {
                if is_valid(ty) {
                    read(part)
                } else {
                    "None".into()
                }
            },
        )
    };
    let lingers = part(0, lingers, |ty| ty.is_atom(), &flag);
    let seconds = part(1, seconds, |ty| ty.is_integer(), &|value| {
        format!("Some({})", low_bits(value, representation))
    });
    Some(format!(
        "{{ let _lingers: Option<bool> = {lingers}; let _seconds: Option<i32> = {seconds}; \
         _lingers.zip(_seconds) }}"
    ))
}

/// A referenced atom as a boolean, or None for another one.
fn flag(value: &str) -> String {
    format!("match *({value}) {{ \"true\" => Some(true), \"false\" => Some(false), _ => None }}")
}

fn is_negative(value: &str, representation: Representation<'_>) -> String {
    if representation.bigint {
        format!(
            "match {value} {{ Integer::Small(_number) => *_number < 0, \
             Integer::Big(_number) => _number.as_ref() < &IBig::from(0) }}"
        )
    } else {
        format!("(*({value}) < 0)")
    }
}

/// The 32 bits that OTP keeps of a number.
fn low_bits(value: &str, representation: Representation<'_>) -> String {
    if representation.bigint {
        format!(
            "match {value} {{ Integer::Small(_number) => *_number as i32, \
             Integer::Big(_number) => u32::try_from(&(_number.as_ref() & IBig::from(u32::MAX))) \
             .unwrap_or(0) as i32 }}"
        )
    } else {
        format!("(*({value}) as i32)")
    }
}
