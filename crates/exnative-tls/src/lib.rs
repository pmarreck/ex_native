//! TLS peer policies shared by direct connections and TCP upgrades.
#![forbid(unsafe_code)]

mod certificate;
mod owner;
mod server;
mod stream;
mod verify;

pub use owner::{Reservation, Socket, SocketOwner, SocketPool};
use rustls::client::Resumption;
use rustls::crypto::aws_lc_rs;
use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{ClientConfig, ClientConnection, RootCertStore, version};
pub use server::ServerPolicy;
use std::sync::Arc;
pub use stream::{TlsStream, UpgradeError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Versions {
    Tls12,
    Tls13,
    Both,
}

impl Versions {
    fn supported(self) -> &'static [&'static rustls::SupportedProtocolVersion] {
        static SUPPORTED: [&rustls::SupportedProtocolVersion; 2] =
            [&version::TLS13, &version::TLS12];
        match self {
            Self::Tls12 => &SUPPORTED[1..],
            Self::Tls13 => &SUPPORTED[..1],
            Self::Both => &SUPPORTED,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Hostnames {
    /// OTP's default DNS comparison requires an exact subject alternative name.
    #[default]
    Exact,
    /// Explicit HTTPS matching permits a single wildcard label.
    Https,
}

#[derive(Debug, PartialEq)]
pub enum ConfigError {
    MissingAuthorities,
    InvalidAuthority(usize),
    InvalidAlpn,
    InvalidServerName,
    Backend(rustls::Error),
}

/// The verifier is immutable and bound to these authorities. Sessions are
/// never resumed across connections, even if the policy is reused.
#[derive(Clone, Debug)]
pub struct ClientPolicy(Arc<ClientConfig>);

fn validate_alpn(alpn: &[Vec<u8>]) -> Result<(), ConfigError> {
    // RFC 7301 uses a one-byte length per name. Cap the complete list at
    // 16 KiB so the surrounding extensions and handshake lengths still fit.
    let mut remaining = 16 * 1024;
    for protocol in alpn {
        if protocol.is_empty() || protocol.len() > 255 || protocol.len() >= remaining {
            return Err(ConfigError::InvalidAlpn);
        }
        remaining -= protocol.len() + 1;
    }
    Ok(())
}

fn server_name(name: &str) -> Result<ServerName<'static>, ConfigError> {
    ServerName::try_from(name)
        .map(|name| name.to_owned())
        .map_err(|_| ConfigError::InvalidServerName)
}

impl ClientPolicy {
    /// Pass DER trust roots and opaque, nonempty protocol names. The ALPN
    /// list may be absent (empty), or at most 16 KiB including length bytes.
    pub fn new(
        versions: Versions,
        hostnames: Hostnames,
        authorities: &[CertificateDer<'_>],
        alpn: &[Vec<u8>],
    ) -> Result<Self, ConfigError> {
        if authorities.is_empty() {
            return Err(ConfigError::MissingAuthorities);
        }
        let mut roots = RootCertStore::empty();
        let mut authorities_info = Vec::with_capacity(authorities.len());
        for (index, der) in authorities.iter().enumerate() {
            let info = certificate::Authority::parse(der)
                .map_err(|_| ConfigError::InvalidAuthority(index))?;
            authorities_info.push(info);
            roots
                .add(der.clone())
                .map_err(|_| ConfigError::InvalidAuthority(index))?;
        }
        validate_alpn(alpn)?;
        let provider = Arc::new(aws_lc_rs::default_provider());
        let verifier =
            verify::verified_peer(roots, authorities_info, Arc::clone(&provider), hostnames)?;
        let mut config = ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(versions.supported())
            .map_err(ConfigError::Backend)?
            .dangerous()
            .with_custom_certificate_verifier(verifier)
            .with_no_client_auth();
        config.resumption = Resumption::disabled();
        config.alpn_protocols = alpn.to_vec();
        Ok(Self(Arc::new(config)))
    }

    /// Use the requested DNS name or IP address, independently of the
    /// transport's resolved address. Never fall back to a disabled check.
    pub fn connect(&self, name: &str) -> Result<ClientConnection, ConfigError> {
        ClientConnection::new(Arc::clone(&self.0), server_name(name)?).map_err(ConfigError::Backend)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authority_errors_are_explicit() {
        let policy = |roots: &[CertificateDer<'_>]| {
            ClientPolicy::new(Versions::Both, Hostnames::default(), roots, &[]).unwrap_err()
        };
        assert_eq!(policy(&[]), ConfigError::MissingAuthorities);
        assert_eq!(
            policy(&[CertificateDer::from(vec![0])]),
            ConfigError::InvalidAuthority(0)
        );
    }

    #[test]
    fn invalid_names_never_disable_verification() {
        for name in ["", "*.example.test", "bad\0name", "https://example.test"] {
            assert_eq!(
                server_name(name).unwrap_err(),
                ConfigError::InvalidServerName
            );
        }
        for ip in ["127.0.0.1", "::1"] {
            assert!(matches!(server_name(ip), Ok(ServerName::IpAddress(_))));
        }
    }

    #[test]
    fn alpn_limits_include_length_bytes() {
        assert_eq!(validate_alpn(&[]), Ok(()));
        for size in [0, 256] {
            assert_eq!(
                validate_alpn(&[vec![1; size]]),
                Err(ConfigError::InvalidAlpn)
            );
        }
        let mut list = vec![vec![0xff; 255]; 64];
        assert_eq!(validate_alpn(&list), Ok(()));
        list.push(vec![1]);
        assert_eq!(validate_alpn(&list), Err(ConfigError::InvalidAlpn));
    }
}
