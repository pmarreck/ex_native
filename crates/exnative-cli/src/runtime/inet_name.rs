/// What the text of a host says about its address.
#[derive(Debug, Eq, PartialEq)]
enum HostText {
    Address(std::net::IpAddr),
    /// An address with the name of a network interface, which only the system
    /// can check.
    Interface,
    /// Text that names no host and is no address either.
    Unknown,
    Name,
}

impl HostText {
    /// As glibc does for OTP, read digits and dots as an IPv4 address and
    /// never look them up.
    fn of(host: &str) -> Self {
        if host.contains([':', '%']) {
            return Self::ipv6(host);
        }
        // The C library of Linux applications would read hexadecimal numbers
        // as an address too, but OTP takes them for a name.
        let numeric = host
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.')
            || (cfg!(target_os = "linux") && ipv4(host, true).is_some());
        if !numeric {
            return Self::Name;
        }
        ipv4(host, false).map_or(Self::Unknown, |ip| Self::Address(ip.into()))
    }

    fn ipv6(host: &str) -> Self {
        let (address, scope) = match host.split_once('%') {
            Some((address, scope)) => (address, Some(scope)),
            None => (host, None),
        };
        let Ok(ip) = address.parse::<std::net::Ipv6Addr>() else {
            return Self::Unknown;
        };
        let Some(scope) = scope else {
            return Self::Address(ip.into());
        };
        if !scope.is_empty() && scope.bytes().all(|byte| byte.is_ascii_digit()) {
            return match scope.parse::<u32>() {
                Ok(_) => Self::Address(ip.into()),
                Err(_) => Self::Unknown,
            };
        }
        let link_local = ip.is_unicast_link_local() || ip.segments()[0] & 0xff0f == 0xff02;
        if link_local {
            Self::Interface
        } else {
            Self::Unknown
        }
    }
}

/// An IPv4 address of one to four numbers, of which the last one fills the
/// bytes that remain. A leading zero makes a number octal.
fn ipv4(text: &str, hexadecimal: bool) -> Option<std::net::Ipv4Addr> {
    let mut parts = Vec::new();
    for part in text.split('.') {
        let hex = part.strip_prefix("0x").or_else(|| part.strip_prefix("0X"));
        let (digits, radix) = match hex {
            Some(digits) if hexadecimal => (digits, 16),
            _ if part.starts_with('0') => (part, 8),
            _ => (part, 10),
        };
        // The conversion would accept a sign.
        if parts.len() == 4 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        parts.push(u32::from_str_radix(digits, radix).ok()?);
    }
    let last = parts.pop()?;
    let mut address = 0;
    for (index, part) in parts.iter().enumerate() {
        address |= u32::from(u8::try_from(*part).ok()?) << (24 - 8 * index);
    }
    let room = u32::MAX >> (8 * parts.len());
    (last <= room).then(|| (address | last).into())
}

/// Whether a host is this system itself. Its name may be a short one or have a
/// domain, and OTP knows it by both.
fn is_own_name(host: &str, own: &str) -> bool {
    let short = own.split('.').next().unwrap_or(own);
    !short.is_empty() && (host.eq_ignore_ascii_case(own) || host.eq_ignore_ascii_case(short))
}
