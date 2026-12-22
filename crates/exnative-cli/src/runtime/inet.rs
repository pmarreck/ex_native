use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, ToSocketAddrs};
use std::time::Duration;

use tokio::sync::{Semaphore, oneshot};

// OTP stops waiting for the system after this long.
const LOOKUP_TIMEOUT: Duration = Duration::from_secs(8);
// Each lookup takes a thread, and a slow one keeps it.
static LOOKUPS: Semaphore = Semaphore::const_new(64);

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Family {
    Inet,
    Inet6,
}

impl Family {
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "inet" => Some(Self::Inet),
            "inet6" => Some(Self::Inet6),
            _ => None,
        }
    }

    fn includes(self, ip: &IpAddr) -> bool {
        ip.is_ipv6() == (self == Self::Inet6)
    }

    fn loopback(self) -> IpAddr {
        match self {
            Self::Inet => Ipv4Addr::LOCALHOST.into(),
            Self::Inet6 => Ipv6Addr::LOCALHOST.into(),
        }
    }
}

pub enum Host {
    Address(IpAddr),
    Name(String),
}

impl Host {
    /// OTP refuses a name with a space, a control character or a character
    /// beyond ASCII.
    pub fn name(bytes: impl IntoIterator<Item = u8>) -> Option<Self> {
        let visible = |byte: u8| byte.is_ascii_graphic().then(|| char::from(byte));
        bytes
            .into_iter()
            .map(visible)
            .collect::<Option<_>>()
            .map(Self::Name)
    }
}

/// The addresses of a host that is one itself. OTP checks its parts before
/// the family.
pub fn address(ip: Option<IpAddr>, family: Option<Family>) -> Result<Vec<IpAddr>, &'static str> {
    let ip = ip.ok_or("einval")?;
    if family.is_some_and(|family| family.includes(&ip)) {
        Ok(vec![ip])
    } else {
        Err("eafnosupport")
    }
}

/// The addresses of a host, or an error for one that is neither an address nor
/// a name.
pub async fn lookup(
    host: Option<Host>,
    family: Option<Family>,
) -> Result<Vec<IpAddr>, &'static str> {
    let name = match host {
        Some(Host::Name(name)) => name,
        Some(Host::Address(ip)) => return address(Some(ip), family),
        None => return Err("einval"),
    };
    let family = family.ok_or("einval")?;
    let mut found = match HostText::of(&name) {
        HostText::Address(ip) => vec![ip],
        HostText::Unknown => Vec::new(),
        HostText::Interface | HostText::Name => ask_system(name.clone()).await,
    };
    found.retain(|ip| family.includes(ip));
    if found.is_empty() && own_name().is_some_and(|own| is_own_name(&name, &own)) {
        found.push(family.loopback());
    }
    if found.is_empty() {
        return Err("nxdomain");
    }
    Ok(found)
}

/// A program can exit during a lookup, as on the VM. It would wait for one of
/// the runtime's blocking tasks, so this uses a thread of its own.
async fn ask_system(name: String) -> Vec<IpAddr> {
    let answer = async {
        let permit = LOOKUPS.acquire().await.ok()?;
        let (sender, receiver) = oneshot::channel();
        std::thread::Builder::new()
            .spawn(move || {
                let _permit = permit;
                let _ = sender.send(resolve(&name));
            })
            .ok()?;
        receiver.await.ok()
    };
    let answer = tokio::time::timeout(LOOKUP_TIMEOUT, answer).await;
    answer.ok().flatten().unwrap_or_default()
}

/// Host names have no case, but the C library of Linux applications compares
/// it when it reads the hosts file, where names are usually in lower case.
/// It also puts addresses that the system cannot reach last, where OTP keeps the
/// order of the hosts file or the name server.
fn resolve(name: &str) -> Vec<IpAddr> {
    let find = |name: &str| match (name, 0).to_socket_addrs() {
        Ok(addresses) => addresses.map(|address| address.ip()).collect(),
        Err(_) => Vec::new(),
    };
    let lower = name.to_ascii_lowercase();
    let found = find(&lower);
    if found.is_empty() && lower != name {
        return find(name);
    }
    found
}

/// The name of this system, which OTP finds even if nothing else knows it.
/// Only Linux tells it without a foreign call.
fn own_name() -> Option<String> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let name = std::fs::read_to_string("/proc/sys/kernel/hostname").ok()?;
    Some(name.trim_end().to_owned())
}
