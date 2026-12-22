use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// The text of an address as OTP writes it. The standard library writes the
/// same but for IPv4 addresses in the last two groups after zeros, and for
/// the scope that OTP keeps in the second group.
pub fn address(ip: IpAddr) -> String {
    let IpAddr::V6(ip) = ip else {
        return ip.to_string();
    };
    match ip.segments() {
        [0, 0, 0, 0, 0, 0, high, low] if (high, low) > (0, 1) => {
            let ip = Ipv4Addr::from(u32::from(high) << 16 | u32::from(low));
            format!("::{ip}")
        }
        [link @ (0xfe80 | 0xff02), scope, c, d, e, f, g, h] if scope != 0 => {
            let ip = Ipv6Addr::from([link, 0, c, d, e, f, g, h]);
            format!("{ip}%0{scope}")
        }
        _ => ip.to_string(),
    }
}
