use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use super::FunctionClauseInfo;

const fn clause(name: &'static str, arity: i64, formatted: &'static str) -> FunctionClauseInfo {
    FunctionClauseInfo {
        module: "inet_parse",
        name,
        arity,
        formatted,
    }
}

static IPV4: FunctionClauseInfo = clause("ipv4_addr", 2, ":inet_parse.ipv4_addr/2");
static STRICT_IPV4: FunctionClauseInfo =
    clause("ipv4strict_addr", 2, ":inet_parse.ipv4strict_addr/2");
static IPV4_FIELD: FunctionClauseInfo = clause("ipv4_field", 4, ":inet_parse.ipv4_field/4");
static STRIP_ZEROS: FunctionClauseInfo = clause("strip0", 1, ":inet_parse.strip0/1");
static SCOPE: FunctionClauseInfo = clause("ipv6_addr_scope", 5, ":inet_parse.ipv6_addr_scope/5");

pub enum Refusal {
    Invalid,
    /// The function of OTP that has no clause for the rest of the term.
    NoClause(&'static FunctionClauseInfo),
}
use Refusal::{Invalid, NoClause};

/// The rest of a term to parse: the characters of a list, and whether the
/// list ends after them or is improper. A term that is no list has neither
/// characters nor an end. A zero stands for an item that is no byte.
#[derive(Clone, Copy)]
pub struct Text<'a> {
    chars: &'a [u8],
    proper: bool,
}

impl<'a> Text<'a> {
    pub fn new(chars: &'a [u8], proper: bool) -> Self {
        Self { chars, proper }
    }

    fn is_list(self) -> bool {
        self.proper || !self.chars.is_empty()
    }

    fn is_end(self) -> bool {
        self.proper && self.chars.is_empty()
    }

    fn after(self, prefix: &[u8]) -> Option<Self> {
        let chars = self.chars.strip_prefix(prefix)?;
        Some(Self { chars, ..self })
    }

    fn skip(self, count: usize) -> Self {
        Self {
            chars: &self.chars[count..],
            ..self
        }
    }

    fn strip_zeros(self) -> Result<Self, Refusal> {
        let zeros = self.chars.iter().take_while(|&&byte| byte == b'0').count();
        let rest = self.skip(zeros);
        if rest.is_list() {
            Ok(rest)
        } else {
            Err(NoClause(&STRIP_ZEROS))
        }
    }

    /// One of the numbers of an IPv4 address, and the text of the next one.
    /// An octal number has lost its leading zeros already. As in OTP, any
    /// other one may have a sign.
    fn number(self, radix: u32, room: usize) -> Result<(u64, Option<Self>), Refusal> {
        let octal = radix == 8;
        let dot = self.chars.iter().position(|&byte| byte == b'.');
        let (digits, _) = self.chars.split_at(dot.unwrap_or(self.chars.len()));
        if digits.len() > room || (!octal && digits.starts_with(b"0")) {
            return Err(Invalid);
        }
        if dot.is_none() && !self.proper {
            return Err(NoClause(&IPV4_FIELD));
        }
        let number = match digits {
            [] if octal => 0,
            [b'+' | b'-', ..] if octal => return Err(Invalid),
            _ => std::str::from_utf8(digits)
                .ok()
                .and_then(|digits| i64::from_str_radix(digits, radix).ok())
                .and_then(|number| u64::try_from(number).ok())
                .ok_or(Invalid)?,
        };
        let rest = self.skip(digits.len());
        match rest.chars {
            [] => Ok((number, None)),
            [_, _, ..] => Ok((number, Some(rest.skip(1)))),
            _ => Err(Invalid),
        }
    }

    /// One to four hexadecimal digits.
    fn group(self) -> Result<(u16, Self), Refusal> {
        let digits = self.chars.iter().take(4);
        let digits = digits.map_while(|&byte| char::from(byte).to_digit(16));
        let (count, group) = digits.fold((0, 0), |(count, group), digit| {
            (count + 1, group << 4 | digit as u16)
        });
        let rest = self.skip(count);
        if count > 0 && rest.is_list() {
            Ok((group, rest))
        } else {
            Err(Invalid)
        }
    }

    /// The number of an interface. OTP takes one only after a zero, and reads
    /// any other text as the name of an interface it does not know.
    fn scope(self) -> Result<u16, Refusal> {
        if !self.proper {
            return Err(NoClause(&SCOPE));
        }
        let [b'0', digits @ ..] = self.chars else {
            return Ok(0);
        };
        digits
            .iter()
            .try_fold(0_u16, |scope, &byte| {
                let digit = char::from(byte).to_digit(10)?;
                scope.checked_mul(10)?.checked_add(digit as u16)
            })
            .ok_or(Invalid)
    }
}

pub fn address(text: Text<'_>) -> Result<IpAddr, Refusal> {
    either(text, ipv4)
}

pub fn strict_address(text: Text<'_>) -> Result<IpAddr, Refusal> {
    either(text, strict_ipv4)
}

pub fn ipv4_address(text: Text<'_>) -> Result<IpAddr, Refusal> {
    ipv4(text).map(IpAddr::from)
}

pub fn strict_ipv4_address(text: Text<'_>) -> Result<IpAddr, Refusal> {
    strict_ipv4(text).map(IpAddr::from)
}

/// Also takes an IPv4 address and maps it to an IPv6 one.
pub fn ipv6_address(text: Text<'_>) -> Result<IpAddr, Refusal> {
    match ipv4(text) {
        Ok(ip) => Ok(ip.to_ipv6_mapped().into()),
        Err(Invalid) => strict_ipv6_address(text),
        Err(refusal) => Err(refusal),
    }
}

pub fn strict_ipv6_address(text: Text<'_>) -> Result<IpAddr, Refusal> {
    strict_ipv6(text).map(IpAddr::from)
}

fn either(
    text: Text<'_>,
    ipv4: impl Fn(Text<'_>) -> Result<Ipv4Addr, Refusal>,
) -> Result<IpAddr, Refusal> {
    if !text.is_list() {
        return Err(Invalid);
    }
    match ipv4(text) {
        Err(Invalid) => strict_ipv6_address(text),
        result => result.map(IpAddr::from),
    }
}

/// One to four numbers, of which the last one fills the bytes that remain.
/// Each may be decimal, octal or hexadecimal, as in C.
fn ipv4(mut text: Text<'_>) -> Result<Ipv4Addr, Refusal> {
    let mut numbers = Vec::new();
    let last = loop {
        if numbers.len() == 4 {
            return Err(Invalid);
        }
        let (number, rest) = match text.chars {
            [b'0', b'x' | b'X', ..] => text.skip(2).strip_zeros()?.number(16, 8)?,
            [b'0', ..] => text.skip(1).strip_zeros()?.number(8, 11)?,
            _ if text.is_list() => text.number(10, 10)?,
            _ => return Err(NoClause(&IPV4)),
        };
        let Some(rest) = rest else { break number };
        numbers.push(number);
        text = rest;
    };
    let mut address = u32::try_from(last).map_err(|_| Invalid)?;
    if address > u32::MAX >> (8 * numbers.len()) {
        return Err(Invalid);
    }
    for (index, number) in numbers.into_iter().enumerate() {
        let byte = u8::try_from(number).map_err(|_| Invalid)?;
        address |= u32::from(byte) << (24 - 8 * index);
    }
    Ok(address.into())
}

/// Four decimal numbers without leading zeros.
fn strict_ipv4(mut text: Text<'_>) -> Result<Ipv4Addr, Refusal> {
    let mut numbers = Vec::new();
    loop {
        if numbers.len() == 4 && !text.chars.is_empty() {
            return Err(Invalid);
        }
        let (number, rest) = if text.proper && text.chars == b"0" {
            (0, None)
        } else if let Some(rest) = text.after(b"0.") {
            (0, Some(rest))
        } else if text.is_list() {
            text.number(10, 3)?
        } else {
            return Err(NoClause(&STRICT_IPV4));
        };
        numbers.push(number);
        let Some(rest) = rest else { break };
        text = rest;
    }
    // As in OTP, the range counts only once all of the text is read.
    let bytes = numbers.into_iter().map(u8::try_from);
    let bytes = bytes.collect::<Result<Vec<_>, _>>().map_err(|_| Invalid)?;
    let bytes = <[u8; 4]>::try_from(bytes).map_err(|_| Invalid)?;
    Ok(bytes.into())
}

fn strict_ipv6(mut text: Text<'_>) -> Result<Ipv6Addr, Refusal> {
    let mut head = Vec::new();
    // The groups after a "::", once there is one.
    let mut tail = None;
    if let Some(rest) = text.after(b"::") {
        if rest.is_end() {
            return Ok(Ipv6Addr::UNSPECIFIED);
        }
        tail = Some(Vec::new());
        text = rest;
    }
    let scope = loop {
        let (group, rest) = text.group()?;
        let count = head.len() + tail.as_ref().map_or(0, Vec::len) + 1;
        let short = tail.is_some();
        let groups = tail.as_mut().unwrap_or(&mut head);
        if rest.chars.starts_with(b".") {
            // The group was the start of an IPv4 address, which takes two.
            let fits = if short { count <= 6 } else { count == 7 };
            if !fits {
                return Err(Invalid);
            }
            let [a, b, c, d] = strict_ipv4(text)?.octets();
            groups.extend([u16::from_be_bytes([a, b]), u16::from_be_bytes([c, d])]);
            break None;
        }
        groups.push(group);
        if short || count == 8 {
            if rest.is_end() {
                break None;
            }
            if let Some(scope) = rest.after(b"%") {
                break Some(scope);
            }
        }
        if let Some(rest) = rest.after(b"::").filter(|_| !short && count <= 7) {
            tail = Some(Vec::new());
            if rest.is_end() {
                break None;
            }
            if let Some(scope) = rest.after(b"%") {
                break Some(scope);
            }
            if count == 7 {
                return Err(Invalid);
            }
            text = rest;
            continue;
        }
        let more = if short { count <= 6 } else { count <= 7 };
        text = rest.after(b":").filter(|_| more).ok_or(Invalid)?;
    };
    let tail = tail.unwrap_or_default();
    let mut groups = [0; 8];
    groups[..head.len()].copy_from_slice(&head);
    groups[8 - tail.len()..].copy_from_slice(&tail);
    if let Some(scope) = scope {
        let scope = scope.scope()?;
        // OTP keeps the scope of such an address in its second group.
        if !matches!(groups, [0xfe80 | 0xff02, 0, ..]) {
            return Err(Invalid);
        }
        groups[1] = scope;
    }
    Ok(groups.into())
}
