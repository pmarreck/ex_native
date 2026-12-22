use super::{FunctionId, InetCall, InetOperation, IpFamily, Mapping, Representation, Shape, Type};
use super::{expression, integer_option, process_timer, references};
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub(super) fn emit<'a>(
    expression_type: Type,
    call: &'a InetCall,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    use InetOperation::*;
    rust.push_str("{ ");
    for (index, argument) in call.args.iter().enumerate() {
        write!(rust, "let _inet_arg{index} = ").unwrap();
        expression(argument, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
    if let Some(timeout) = call.args.get(2).filter(|timeout| timeout.ty.is_integer()) {
        rust.push_str(&check_timeout("_inet_arg2", timeout.ty, representation));
    }
    let shapes = representation.shapes;
    let (operation, found) = match call.operation {
        SocketName | PeerName => {
            let method = if call.operation == SocketName {
                "sockname"
            } else {
                "peername"
            };
            let address = ip_tuple("_found.ip()", call.address, representation);
            let port = integer("_found.port()", representation);
            (
                socket_name(call.args[0].ty, method, representation),
                format!("ExnShared::new(({address}, {port}))"),
            )
        }
        Address => (
            lookup(call, representation),
            ip_tuple("_found[0]", call.address, representation),
        ),
        Addresses => {
            let address = ip_tuple("_address", call.address, representation);
            (
                lookup(call, representation),
                format!("List::from_values(_found.into_iter().map(|_address| {address}))"),
            )
        }
    };
    let success = format!("ExnShared::new((\"ok\", {found}))");
    let success = shapes.convert(&success, call.success, expression_type);
    let error = "ExnShared::new((\"error\", _error))";
    let error = shapes.convert(error, call.error, expression_type);
    write!(
        rust,
        "match {operation} {{ Ok(_found) => {success}, Err(_error) => {error} }} }}"
    )
    .unwrap();
}

/// The socket address that one of a socket's two methods for it reports.
fn socket_name(ty: Type, method: &str, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    references::variants("&_inet_arg0", ty, "_socket", shapes, |socket, ty| {
        // The sockets of both families share one Rust type.
        let error = match shapes.get(shapes.alternatives(&ty)[0]) {
            Some(Shape::TcpSocket) => "tcp_runtime::TcpError",
            _ => "udp_runtime::UdpError",
        };
        format!("({socket}).{method}().map_err({error}::atom)")
    })
}

/// The addresses of a host, which only a name can make the program wait for.
fn lookup(call: &InetCall, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    let host = host(
        "&_inet_arg0",
        call.args[0].ty,
        call.suspends,
        representation,
    );
    let family = references::variants(
        "&_inet_arg1",
        call.args[1].ty,
        "_family",
        shapes,
        |family, ty| {
            if ty.is_atom() {
                format!("inet_runtime::Family::named({family})")
            } else {
                "None".into()
            }
        },
    );
    if call.suspends {
        format!("inet_runtime::lookup({host}, {family}).await")
    } else {
        format!("inet_runtime::address({host}, {family})")
    }
}

/// A family that the compiler knows, as the runtime names it.
pub(super) fn family(family: IpFamily) -> &'static str {
    match family {
        IpFamily::Inet => "inet_runtime::Family::Inet",
        IpFamily::Inet6 => "inet_runtime::Family::Inet6",
    }
}

/// A referenced term as the host to look up, or None if OTP refuses it. Unless
/// it may be a name, it is just an address.
pub(super) fn host(
    value: &str,
    ty: Type,
    may_be_name: bool,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    references::variants(value, ty, "_host", shapes, |host, ty| {
        if ty.is_atom() {
            return format!("inet_runtime::Host::name(({host}).bytes())");
        }
        if let Some(address) = address(host, ty, representation) {
            return if may_be_name {
                format!("{address}.map(inet_runtime::Host::Address)")
            } else {
                address
            };
        }
        if shapes.is_elixir_list(ty) {
            let text = charlist(host, ty, representation);
            return format!(
                "{{ let (_text, _proper) = {text}; \
                 _proper.then_some(_text).and_then(inet_runtime::Host::name) }}"
            );
        }
        "None".into()
    })
}

/// The address that a referenced tuple stands for, or None unless every part of
/// it is an integer in range. No other term can be one.
pub(super) fn address(value: &str, ty: Type, representation: Representation<'_>) -> Option<String> {
    let Some(Shape::Tuple(parts)) = representation.shapes.get(ty) else {
        return None;
    };
    let (name, primitive) = match parts.len() {
        4 => ("Ipv4Addr", "u8"),
        8 => ("Ipv6Addr", "u16"),
        _ => return None,
    };
    let parts = parts.iter().enumerate().map(|(index, &ty)| {
        let part = format!("&({value}).{index}");
        let part = number_option(&part, ty, primitive, representation);
        format!("({part})?")
    });
    let parts = parts.collect::<Vec<_>>().join(", ");
    Some(format!(
        "(|| Some(std::net::IpAddr::from(std::net::{name}::new({parts}))))()"
    ))
}

/// The characters of a referenced charlist, and whether the list is proper. A
/// zero stands for an item that is no byte. OTP looks at the list itself, not
/// at lists within it. A term that is no list has no characters and is not
/// proper.
pub(super) fn charlist(value: &str, ty: Type, representation: Representation<'_>) -> String {
    let append = append_characters(value, ty, representation);
    format!(
        "{{ let mut _characters = Vec::<u8>::new(); let _proper = {append}; (_characters, _proper) }}"
    )
}

fn append_characters(value: &str, ty: Type, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    let append = |item: &str, ty| {
        let byte = number_option(item, ty, "u8", representation);
        format!("_characters.push(({byte}).unwrap_or(0));")
    };
    references::variants(value, ty, "_part", shapes, |part, ty| {
        match shapes.get(ty) {
            Some(Shape::ImproperCons { head, tail }) => {
                let head = append(&format!("&({part}).0"), *head);
                let tail = append_characters(&format!("&({part}).1"), *tail, representation);
                format!("{{ {head} {tail} }}")
            }
            Some(Shape::ImproperList { item, terminal }) => {
                let items = append("_item", *item);
                let tail = append_characters(&format!("&({part}).1"), *terminal, representation);
                format!("{{ for _item in ({part}).0.iter() {{ {items} }} {tail} }}")
            }
            Some(Shape::RecursiveList(leaf)) => {
                let leaf = append("_leaf", *leaf);
                format!(
                    "{{ for _item in ({part}).iter() {{ match _item {{ \
                 RecursiveItem::Leaf(_leaf) => {{ {leaf} }}, \
                 RecursiveItem::Branch(_) => _characters.push(0) }} }} true }}"
                )
            }
            _ => match shapes.list_element(ty) {
                Some(None) => "true".into(),
                Some(Some(element)) => {
                    let item = append("_item", element);
                    format!("{{ for _item in ({part}).iter() {{ {item} }} true }}")
                }
                None => "false".into(),
            },
        }
    })
}

/// A referenced term as a number, or None if it is another term or out of
/// range.
pub(super) fn number_option(
    value: &str,
    ty: Type,
    primitive: &str,
    representation: Representation<'_>,
) -> String {
    references::variants(value, ty, "_number", representation.shapes, |number, ty| {
        if ty.is_integer() {
            integer_option(&format!("(*({number}))"), primitive, representation)
        } else {
            format!("None::<{primitive}>")
        }
    })
}

/// OTP starts a timer for the call, but its system lookup never reads it. So
/// all that a timeout can do is to be out of the timer's range, which OTP
/// finds before it looks at the host.
fn check_timeout(value: &str, ty: Type, representation: Representation<'_>) -> String {
    let negative = process_timer::argument(1, "out of range");
    let large = process_timer::argument(1, "exceeds the maximum supported time value");
    let other = if representation.bigint {
        format!(
            "if matches!(&{value}, Integer::Big(number) if number.as_ref() > &IBig::from(0)) {{ {large} }} else {{ {negative} }}"
        )
    } else {
        negative
    };
    let milliseconds = number_option(&format!("&{value}"), ty, "u64", representation);
    format!(
        "match {milliseconds} {{ \
         Some(ms) if exn_relative_timer_fits(ms, exn_monotonic_origin().elapsed()) => {{}} \
         Some(_) => {large}, None => {{ {other}; }} }} "
    )
}

/// An IP address as a tuple of integers. If the type allows one size only, the
/// address is of that family.
pub(super) fn ip_tuple(value: &str, address: Type, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    let families = shapes.alternatives(&address);
    let mut code = format!("match {value} {{ ");
    for &family in families {
        let Some(Shape::Tuple(parts)) = shapes.get(family) else {
            unreachable!("an IP address is a tuple")
        };
        let (variant, split) = if parts.len() == 8 {
            ("V6", "segments")
        } else {
            ("V4", "octets")
        };
        let parts = (0..parts.len())
            .map(|part| integer(&format!("_parts[{part}]"), representation))
            .collect::<Vec<_>>()
            .join(", ");
        let tuple = shapes.convert(&format!("ExnShared::new(({parts}))"), family, address);
        write!(
            code,
            "std::net::IpAddr::{variant}(_address) => {{ let _parts = _address.{split}(); {tuple} }} "
        )
        .unwrap();
    }
    if families.len() == 1 {
        code.push_str("_ => unreachable!(\"an address of the other family\") ");
    }
    code.push('}');
    code
}

pub(super) fn integer(value: &str, representation: Representation<'_>) -> String {
    if representation.bigint {
        format!("Integer::Small(i64::from({value}))")
    } else {
        format!("i64::from({value})")
    }
}

#[cfg(test)]
mod tests {
    include!("../runtime/inet_name.rs");

    // The networking fixture compares numeric hosts with OTP. No fixture can
    // know the name of the system that runs it.
    #[test]
    fn knows_its_own_name() {
        for host in ["web1", "WEB1", "web1.example.org", "Web1.Example.Org"] {
            assert!(is_own_name(host, "web1.example.org"), "{host}");
        }
        for host in ["", "web", "web1.", "web1.example", "example.org"] {
            assert!(!is_own_name(host, "web1.example.org"), "{host}");
        }
        assert!(!is_own_name("", ""));
        assert!(is_own_name("web1", "Web1"));
    }

    #[test]
    fn asks_the_system_about_names_and_interfaces_only() {
        for host in ["localhost", "a..b", "1.2.3.4a", "1e3", "0x", "+1", "é"] {
            assert_eq!(HostText::of(host), HostText::Name, "{host}");
        }
        for host in ["fe80::1%lo", "ff02::1%lo", "febf::1%x"] {
            assert_eq!(HostText::of(host), HostText::Interface, "{host}");
        }
        for host in [
            "fec0::1%lo",
            "::1%lo",
            "fe80::1%4294967296",
            "a:b",
            "%lo",
            "1.",
            "",
        ] {
            assert_eq!(HostText::of(host), HostText::Unknown, "{host}");
        }
    }

    // OTP takes these for names, and no hosts file or domain has them.
    #[cfg(target_os = "linux")]
    #[test]
    fn reads_no_hexadecimal_address() {
        for host in ["0xdeadbeef", "0X1", "1.2.3.0x4"] {
            assert_eq!(HostText::of(host), HostText::Unknown, "{host}");
        }
    }
}
