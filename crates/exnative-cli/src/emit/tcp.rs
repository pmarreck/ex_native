use super::{FunctionId, Mapping, Representation, TcpCall, TcpOperation, Type};
use super::{coerce, expression};
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub(super) fn emit<'a>(
    expression_type: Type,
    call: &'a TcpCall,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    use TcpOperation::*;
    rust.push_str("{ ");
    for (index, argument) in call.args.iter().enumerate() {
        write!(rust, "let _tcp_arg{index} = ").unwrap();
        expression(argument, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
    let options = format!(
        "tcp_runtime::TcpOptions {{ exit_on_close: {} }}",
        call.exit_on_close
    );
    let operation = match call.operation {
        Listen => {
            let port = unsigned("_tcp_arg0", "u16", representation);
            let address = if call.args.len() == 1 {
                "std::net::Ipv4Addr::UNSPECIFIED".into()
            } else {
                ipv4("_tcp_arg1", representation)
            };
            format!("tcp_runtime::TcpSocket::listen({address}, {port}, {options})")
        }
        Accept => {
            let timeout = timeout(call, 1, representation);
            format!("_tcp_arg0.accept({timeout}).await")
        }
        Connect => {
            let address = ipv4("_tcp_arg0", representation);
            let port = unsigned("_tcp_arg1", "u16", representation);
            let timeout = timeout(call, 2, representation);
            format!(
                "tcp_runtime::TcpSocket::connect({address}, {port}, {options}, {timeout}).await"
            )
        }
        Receive => {
            let length = unsigned("_tcp_arg1", "usize", representation);
            let timeout = timeout(call, 2, representation);
            format!("_tcp_arg0.recv({length}, {timeout}).await")
        }
        Send => "_tcp_arg0.send(_tcp_arg1.as_bytes()).await".into(),
        Shutdown => r#"{
            let how = match _tcp_arg1 {
                "read" => std::net::Shutdown::Read,
                "write" => std::net::Shutdown::Write,
                "read_write" => std::net::Shutdown::Both,
                _ => unreachable!("validated TCP shutdown direction"),
            };
            _tcp_arg0.shutdown(how)
        }"#
        .replace('\n', " "),
        Port => "_tcp_arg0.port()".into(),
        Close => {
            rust.push_str("_tcp_arg0.close(); \"ok\" }");
            return;
        }
    };
    let error = call
        .error
        .expect("all TCP operations except close can fail");
    let error = coerce(
        "ExnShared::new((\"error\", _error.atom()))",
        error,
        expression_type,
        representation.shapes,
    );
    let success = match call.operation {
        Listen | Accept | Connect => "ExnShared::new((\"ok\", _value))",
        Receive => "ExnShared::new((\"ok\", Binary::from_buffer(_value)))",
        Port if representation.bigint => {
            "ExnShared::new((\"ok\", Integer::Small(i64::from(_value))))"
        }
        Port => "ExnShared::new((\"ok\", i64::from(_value)))",
        Send | Shutdown => "\"ok\"",
        Close => unreachable!("close was handled above"),
    };
    let success = coerce(
        success,
        call.success,
        expression_type,
        representation.shapes,
    );
    write!(rust, "match {operation} {{ Ok(_value) => {{ ").unwrap();
    if call.operation.creates_socket() {
        rust.push_str("_actor.retain_tcp(&_value); ");
    }
    write!(rust, "{success} }}, Err(_error) => {error} }} }}").unwrap();
}

pub(super) fn ipv4(value: &str, representation: Representation<'_>) -> String {
    let octets = (0..4)
        .map(|field| unsigned(&format!("{value}.{field}"), "u8", representation))
        .collect::<Vec<_>>();
    format!("std::net::Ipv4Addr::new({})", octets.join(", "))
}

fn timeout(call: &TcpCall, index: usize, representation: Representation<'_>) -> String {
    if call
        .args
        .get(index)
        .is_none_or(|argument| argument.ty == Type::Atom)
    {
        return "None".into();
    }
    let milliseconds = unsigned(&format!("_tcp_arg{index}"), "u64", representation);
    format!("Some(std::time::Duration::from_millis({milliseconds}))")
}

pub(super) fn unsigned(value: &str, primitive: &str, representation: Representation<'_>) -> String {
    let conversion = integer_option(value, primitive, representation);
    format!("({conversion}).ok_or(RuntimeError::SocketArgument)?")
}

pub(super) fn integer_option(
    value: &str,
    primitive: &str,
    representation: Representation<'_>,
) -> String {
    if representation.bigint {
        format!(
            "match &{value} {{ Integer::Small(value) => {primitive}::try_from(*value).ok(), Integer::Big(value) => {primitive}::try_from(value.as_ref()).ok() }}"
        )
    } else {
        format!("{primitive}::try_from({value}).ok()")
    }
}
