//! Loopback server for the pinned OTP client in tests/tls/policy.exs.
#![forbid(unsafe_code)]
mod common;
use exnative_tls::{ConfigError, ServerPolicy, Versions};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
use rustls::{AlertDescription, Error, ProtocolVersion};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::time::Duration;

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [version, mode, cert, key, name, expected] = &args[..] else {
        panic!("expected version, mode, chain, key, identity and result")
    };
    let (versions, protocol) = match version.as_str() {
        "12" => (Versions::Tls12, ProtocolVersion::TLSv1_2),
        "13" => (Versions::Tls13, ProtocolVersion::TLSv1_3),
        _ => panic!("unexpected TLS version"),
    };
    let chain = CertificateDer::pem_file_iter(cert)
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let key = PrivateKeyDer::from_pem_file(key).unwrap();
    let policy = ServerPolicy::without_client_auth(
        versions,
        chain,
        key,
        &[b"h2".to_vec(), b"http/1.1".to_vec()],
    );
    if expected == "mismatched_key" {
        assert!(matches!(
            policy,
            Err(ConfigError::Backend(Error::InconsistentKeys(_)))
        ));
        return;
    }
    let policy = policy.unwrap();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    println!("{}", listener.local_addr().unwrap().port());
    let (mut tcp, _) = listener.accept().unwrap();
    let timeout = Some(Duration::from_secs(15));
    tcp.set_read_timeout(timeout).unwrap();
    tcp.set_write_timeout(timeout).unwrap();
    match mode.as_str() {
        "upgrade" => {
            let mut request = [0];
            tcp.read_exact(&mut request).unwrap();
            assert_eq!(&request, b"?");
            tcp.write_all(b"Y").unwrap();
        }
        "direct" => {}
        _ => panic!("unexpected mode"),
    }
    let result = if std::env::var_os("TEST_TOKIO_TLS").is_some() {
        common::on_tokio(tcp, async |tcp| {
            let stream = policy.upgrade(tcp).await?;
            assert_eq!(expected, "ok");
            assert_eq!(stream.version(), Some(protocol));
            assert_eq!(stream.alpn().as_deref(), Some(b"h2".as_slice()));
            check_name(name, stream.server_name().as_deref());
            assert!(stream.certificate().is_none());
            assert_eq!(stream.recv(4).await.unwrap().unwrap(), b"ping");
            stream.send(b"pong").await.unwrap();
            stream.close().await.unwrap();
            Ok(())
        })
    } else {
        let mut conn = policy.accept().unwrap();
        conn.complete_io(&mut tcp).map(|_| {
            assert_eq!(expected, "ok");
            assert_eq!(conn.protocol_version(), Some(protocol));
            assert_eq!(conn.alpn_protocol(), Some(b"h2".as_slice()));
            check_name(name, conn.server_name());
            let mut request = [0; 4];
            let mut stream = rustls::Stream::new(&mut conn, &mut tcp);
            stream.read_exact(&mut request).unwrap();
            assert_eq!(&request, b"ping");
            stream.write_all(b"pong").unwrap();
            stream.flush().unwrap();
            conn.send_close_notify();
            conn.complete_io(&mut tcp).unwrap();
        })
    };
    if let Err(err) = result {
        let Some(Error::AlertReceived(alert)) =
            err.get_ref().and_then(|e| e.downcast_ref::<Error>())
        else {
            panic!("unexpected failure: {err:?}");
        };
        let expected_alert = match expected.as_str() {
            "hostname_check_failed" | "self_issued" => AlertDescription::BadCertificate,
            "unknown_ca" => AlertDescription::UnknownCA,
            "invalid_key_usage" | "path_len" => AlertDescription::HandshakeFailure,
            "key_usage_mismatch" => AlertDescription::UnsupportedCertificate,
            "certificate_expired" => AlertDescription::CertificateExpired,
            _ => panic!("unexpected alert: {alert:?}"),
        };
        assert_eq!(*alert, expected_alert);
    }
}

fn check_name(name: &str, sni: Option<&str>) {
    if name == "127.0.0.1" {
        assert!(sni.is_none());
    } else {
        assert!(sni.unwrap().eq_ignore_ascii_case(name));
    }
}
