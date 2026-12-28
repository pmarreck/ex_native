use super::{ConfigError, Hostnames, certificate};
use rustls::client::WebPkiServerVerifier;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{CertificateError, DigitallySignedStruct, Error, RootCertStore, SignatureScheme};
use std::cell::Cell;
use std::sync::Arc;

pub(super) fn verified_peer(
    roots: RootCertStore,
    authorities: Vec<certificate::Authority>,
    provider: Arc<CryptoProvider>,
    hostnames: Hostnames,
) -> Result<Arc<dyn ServerCertVerifier>, ConfigError> {
    let roots = Arc::new(roots);
    let webpki =
        WebPkiServerVerifier::builder_with_provider(Arc::clone(&roots), Arc::clone(&provider))
            .build()
            .map_err(|_| ConfigError::MissingAuthorities)?;
    Ok(Arc::new(VerifiedPeer {
        webpki,
        hostnames,
        roots,
        authorities,
        provider,
    }))
}

/// Only the standard verifier can produce the acceptance token. The extra
/// policy below may reject a peer, never turn a failed check into success.
#[derive(Debug)]
struct VerifiedPeer {
    webpki: Arc<WebPkiServerVerifier>,
    hostnames: Hostnames,
    roots: Arc<RootCertStore>,
    authorities: Vec<certificate::Authority>,
    provider: Arc<CryptoProvider>,
}

impl VerifiedPeer {
    fn check_path(
        &self,
        path: &webpki::VerifiedPath<'_>,
        now: UnixTime,
    ) -> Result<(), CertificateError> {
        // Use the actual anchor, even if another certificate has an identical
        // subject and public key but different validity dates.
        let authority = self
            .roots
            .roots
            .iter()
            .zip(&self.authorities)
            .find(|(anchor, _)| std::ptr::eq(*anchor, path.anchor()))
            .map(|(_, info)| info)
            .ok_or(CertificateError::UnknownIssuer)?;
        let mut count = 0;
        for issuer in path.intermediate_certificates() {
            certificate::intermediate(&issuer.der())?;
            count += 1;
        }
        authority.check(now, count)
    }
}

impl ServerCertVerifier for VerifiedPeer {
    fn verify_server_cert(
        &self,
        leaf: &CertificateDer<'_>,
        chain: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let verified = self
            .webpki
            .verify_server_cert(leaf, chain, name, ocsp, now)?;
        certificate::leaf(leaf).map_err(Error::InvalidCertificate)?;
        let cert = webpki::EndEntityCert::try_from(leaf)
            .map_err(|_| Error::InvalidCertificate(CertificateError::BadEncoding))?;
        // WebPKI already checked the DNS name or IP address. For OTP's
        // default matcher also require an exact DNS SAN, not just a wildcard.
        if self.hostnames == Hostnames::Exact
            && let ServerName::DnsName(dns) = name
            && !cert
                .valid_dns_names()
                .any(|san| san.eq_ignore_ascii_case(dns.as_ref()))
        {
            return Err(Error::InvalidCertificate(CertificateError::NotValidForName));
        }
        // Rustls returns proof of verification but does not expose the selected
        // path. Ask the same path builder to enforce the extra constraints,
        // allowing alternate valid paths and ignoring unrelated certificates.
        let failure = Cell::new(None);
        cert.verify_for_usage(
            self.provider.signature_verification_algorithms.all,
            &self.roots.roots,
            chain,
            now,
            webpki::KeyUsage::server_auth(),
            None,
            Some(&|path| {
                self.check_path(path, now).map_err(|reason| {
                    failure.set(Some(reason));
                    webpki::Error::UnknownIssuer
                })
            }),
        )
        .map_err(|_| {
            Error::InvalidCertificate(failure.take().unwrap_or(CertificateError::UnknownIssuer))
        })?;
        Ok(verified)
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.webpki.verify_tls12_signature(message, cert, signature)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.webpki.verify_tls13_signature(message, cert, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.webpki.supported_verify_schemes()
    }
}
