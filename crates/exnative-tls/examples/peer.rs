//! Loopback-only witness for tests/tls/policy.exs.
#![forbid(unsafe_code)]
mod common;
use exnative_tls::{ClientPolicy, Hostnames, Versions};
use rustls::pki_types::pem::PemObject;
use rustls::{CertificateError, Error, ProtocolVersion, pki_types::CertificateDer};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::time::Duration;

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let [bundle] = &args[..] {
        let roots = CertificateDer::pem_file_iter(bundle)
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert!(!roots.is_empty());
        ClientPolicy::new(Versions::Both, Hostnames::Exact, &roots, &[]).unwrap();
        println!("Loaded {} trust roots", roots.len());
        return;
    }
    let [port, version, name, root, leaf, mode, matcher] = &args[..] else {
        panic!("expected port, version, name, root, leaf, mode and matcher")
    };
    let (versions, expected) = match version.as_str() {
        "12" => (Versions::Tls12, ProtocolVersion::TLSv1_2),
        "13" => (Versions::Tls13, ProtocolVersion::TLSv1_3),
        _ => panic!("unexpected TLS version"),
    };
    let ca = CertificateDer::from(std::fs::read(root).unwrap());
    let alpn = [b"http/1.1".to_vec(), b"h2".to_vec()];
    let hostnames = match matcher.as_str() {
        "exact" => Hostnames::Exact,
        "https" => Hostnames::Https,
        _ => panic!("unexpected matcher"),
    };
    let policy = ClientPolicy::new(versions, hostnames, &[ca], &alpn).unwrap();
    let timeout = Duration::from_secs(15);
    let mut tcp = TcpStream::connect_timeout(
        &(Ipv4Addr::LOCALHOST, port.parse::<u16>().unwrap()).into(),
        timeout,
    )
    .unwrap();
    tcp.set_read_timeout(Some(timeout)).unwrap();
    tcp.set_write_timeout(Some(timeout)).unwrap();
    match mode.as_str() {
        "upgrade" => {
            tcp.write_all(b"?").unwrap();
            let mut response = [0];
            tcp.read_exact(&mut response).unwrap();
            assert_eq!(&response, b"Y");
        }
        "direct" => {}
        _ => panic!("unexpected mode"),
    }
    if std::env::var_os("TEST_TOKIO_TLS").is_some() {
        let result = common::on_tokio(tcp, async |tcp| {
            let peer = tcp.peer_addr().unwrap();
            let local = tcp.local_addr().unwrap();
            let stream = policy.upgrade(tcp, name).await?;
            assert_eq!(stream.peer_addr().unwrap(), peer);
            assert_eq!(stream.local_addr().unwrap(), local);
            assert_eq!(stream.version(), Some(expected));
            assert_eq!(stream.alpn().as_deref(), Some(b"h2".as_slice()));
            assert_eq!(stream.certificate().unwrap(), std::fs::read(leaf).unwrap());
            stream.send(b"ping").await.unwrap();
            assert_eq!(stream.recv(2).await.unwrap().unwrap(), b"po");
            assert_eq!(stream.recv(2).await.unwrap().unwrap(), b"ng");
            assert_eq!(stream.recv(0).await.unwrap(), None);
            Ok(())
        });
        match result {
            Ok(()) => println!("ok"),
            Err(err) => refusal(err),
        }
        return;
    }
    let mut conn = policy.connect(name).unwrap();
    if let Err(err) = conn.complete_io(&mut tcp) {
        return refusal(err);
    }
    assert_eq!(conn.protocol_version(), Some(expected));
    assert_eq!(conn.alpn_protocol(), Some(b"h2".as_slice()));
    assert_eq!(
        conn.peer_certificates().unwrap()[0].as_ref(),
        std::fs::read(leaf).unwrap()
    );
    let mut stream = rustls::Stream::new(&mut conn, &mut tcp);
    stream.write_all(b"ping").unwrap();
    stream.flush().unwrap();
    let mut response = [0; 4];
    stream.read_exact(&mut response).unwrap();
    assert_eq!(&response, b"pong");
    println!("ok");
}

fn refusal(err: std::io::Error) {
    let Some(Error::InvalidCertificate(reason)) =
        err.get_ref().and_then(|e| e.downcast_ref::<Error>())
    else {
        panic!("unexpected transport or TLS failure: {err:?}");
    };
    let result = match reason {
        CertificateError::UnknownIssuer => "unknown_ca",
        CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. } => {
            "hostname_check_failed"
        }
        CertificateError::ApplicationVerificationFailure => "self_issued",
        CertificateError::InvalidPurpose => "invalid_usage",
        CertificateError::NotValidYet | CertificateError::NotValidYetContext { .. } => {
            "certificate_expired"
        }
        CertificateError::Other(reason)
            if matches!(
                reason.0.downcast_ref::<webpki::Error>(),
                Some(webpki::Error::PathLenConstraintViolated)
            ) =>
        {
            "path_len"
        }
        CertificateError::Expired | CertificateError::ExpiredContext { .. } => {
            "certificate_expired"
        }
        _ => panic!("unexpected certificate failure: {reason:?}"),
    };
    println!("{result}");
}
