use super::{ConfigError, Versions, validate_alpn};
use rustls::crypto::aws_lc_rs;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::server::NoServerSessionStorage;
use rustls::{ServerConfig, ServerConnection};
use std::sync::Arc;

/// A fixed server identity, with no client certificate request. This policy
/// cannot implement listeners that require client authentication.
#[derive(Clone)]
pub struct ServerPolicy(Arc<ServerConfig>);

impl ServerPolicy {
    /// The first certificate must match the key. Supply any intermediate
    /// certificates after it, in order toward the root.
    pub fn without_client_auth(
        versions: Versions,
        chain: Vec<CertificateDer<'static>>,
        key: PrivateKeyDer<'static>,
        alpn: &[Vec<u8>],
    ) -> Result<Self, ConfigError> {
        validate_alpn(alpn)?;
        let provider = Arc::new(aws_lc_rs::default_provider());
        let mut config = ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(versions.supported())
            .map_err(ConfigError::Backend)?
            .with_no_client_auth()
            .with_single_cert(chain, key)
            .map_err(ConfigError::Backend)?;
        config.alpn_protocols = alpn.to_vec();
        config.send_tls13_tickets = 0;
        config.session_storage = Arc::new(NoServerSessionStorage {});
        Ok(Self(Arc::new(config)))
    }

    pub fn accept(&self) -> Result<ServerConnection, ConfigError> {
        ServerConnection::new(Arc::clone(&self.0)).map_err(ConfigError::Backend)
    }
}
