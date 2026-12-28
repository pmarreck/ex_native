//! The webpki trust anchor representation omits the certificate validity
//! interval and key usage. Retain them for the additional path constraints.
use rustls::CertificateError;
use rustls::pki_types::{CertificateDer, UnixTime};
use x509_cert::Certificate;
use x509_cert::der::Decode;
use x509_cert::ext::pkix::{BasicConstraints, KeyUsage, name::DirectoryString};
use x509_cert::name::Name;

#[derive(Debug)]
pub(super) struct Authority {
    eligible: bool,
    start: UnixTime,
    end: UnixTime,
    depth: Option<u8>,
}

impl Authority {
    pub(super) fn parse(der: &CertificateDer<'_>) -> Result<Self, CertificateError> {
        let cert = decode(der)?;
        let tbs = cert.tbs_certificate();
        let constraints = tbs
            .get_extension::<BasicConstraints>()
            .map_err(|_| CertificateError::BadEncoding)?
            .map(|(_, ext)| ext);
        // A supplied intermediate alone would require partial_chain.
        // Only allow self-issued CAs as anchors in the default policy.
        let eligible = tbs.subject() == tbs.issuer()
            && constraints.as_ref().is_some_and(|ext| ext.ca)
            && permits(&cert, KeyUsage::key_cert_sign)?;
        let validity = tbs.validity();
        Ok(Self {
            eligible,
            start: UnixTime::since_unix_epoch(validity.not_before.to_unix_duration()),
            end: UnixTime::since_unix_epoch(validity.not_after.to_unix_duration()),
            depth: constraints.and_then(|ext| ext.path_len_constraint),
        })
    }

    pub(super) fn check(
        &self,
        now: UnixTime,
        intermediates: usize,
    ) -> Result<(), CertificateError> {
        if !self.eligible {
            return Err(CertificateError::UnknownIssuer);
        }
        if now < self.start {
            return Err(CertificateError::NotValidYetContext {
                time: now,
                not_before: self.start,
            });
        }
        if now > self.end {
            return Err(CertificateError::ExpiredContext {
                time: now,
                not_after: self.end,
            });
        }
        if self.depth.is_some_and(|n| intermediates > usize::from(n)) {
            return Err(CertificateError::Other(rustls::OtherError(
                std::sync::Arc::new(webpki::Error::PathLenConstraintViolated),
            )));
        }
        Ok(())
    }
}

fn decode(der: &CertificateDer<'_>) -> Result<Certificate, CertificateError> {
    Certificate::from_der(der).map_err(|_| CertificateError::BadEncoding)
}

fn permits(cert: &Certificate, usage: fn(&KeyUsage) -> bool) -> Result<bool, CertificateError> {
    let extension = cert
        .tbs_certificate()
        .get_extension::<KeyUsage>()
        .map_err(|_| CertificateError::BadEncoding)?;
    Ok(extension.is_none_or(|(_, key)| usage(&key)))
}

pub(super) fn intermediate(der: &CertificateDer<'_>) -> Result<(), CertificateError> {
    if !permits(&decode(der)?, KeyUsage::key_cert_sign)? {
        return Err(CertificateError::InvalidPurpose);
    }
    Ok(())
}

pub(super) fn leaf(der: &CertificateDer<'_>) -> Result<(), CertificateError> {
    let cert = decode(der)?;
    let tbs = cert.tbs_certificate();
    if normalized(tbs.subject()) == normalized(tbs.issuer()) {
        return Err(CertificateError::ApplicationVerificationFailure);
    }
    if !permits(&cert, KeyUsage::digital_signature)? {
        return Err(CertificateError::InvalidPurpose);
    }
    Ok(())
}

// Compare names only to refuse self-issued leaves. Keep RDN boundaries,
// ignore attribute order within each set, and compare directory strings
// across encodings, case and whitespace differences.
fn normalized(name: &Name) -> Vec<Vec<(String, String)>> {
    name.iter_rdn()
        .map(|rdn| {
            let mut attributes = rdn
                .iter()
                .map(|attr| {
                    let text = match DirectoryString::try_from(&attr.value) {
                        Ok(value) => value.value().into_owned(),
                        Err(_) => String::from_utf8_lossy(attr.value.value()).into_owned(),
                    };
                    (
                        attr.oid.to_string(),
                        text.split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ")
                            .to_lowercase(),
                    )
                })
                .collect::<Vec<_>>();
            attributes.sort_unstable();
            attributes
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn recheck_anchor_at_each_connection() {
        let at = |seconds| UnixTime::since_unix_epoch(Duration::from_secs(seconds));
        let root = Authority {
            eligible: true,
            start: at(10),
            end: at(20),
            depth: Some(1),
        };
        assert!(matches!(
            root.check(at(9), 0),
            Err(CertificateError::NotValidYetContext { .. })
        ));
        assert_eq!(root.check(at(10), 0), Ok(()));
        assert_eq!(root.check(at(20), 1), Ok(()));
        assert!(
            matches!(root.check(at(20), 2), Err(CertificateError::Other(reason))
            if matches!(reason.0.downcast_ref::<webpki::Error>(), Some(webpki::Error::PathLenConstraintViolated)))
        );
        assert!(matches!(
            root.check(at(21), 1),
            Err(CertificateError::ExpiredContext { .. })
        ));
    }
}
