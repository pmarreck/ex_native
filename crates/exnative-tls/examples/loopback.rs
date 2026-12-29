//! Architecture check for the provider shipped with the offline SDK.
#![forbid(unsafe_code)]
use exnative_tls::{ClientPolicy, Hostnames, ServerPolicy, UpgradeError, Versions};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
use rustls::{CertificateError, Error, ProtocolVersion};
use std::net::Ipv4Addr;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};

async fn exchange(version: Versions, protocol: ProtocolVersion, hostname: &'static str) {
    let ca = CertificateDer::from_pem_file("ca.pem").unwrap();
    let leaf = CertificateDer::from_pem_file("server.pem").unwrap();
    let key = PrivateKeyDer::from_pem_file("server.key").unwrap();
    let alpn = [b"h2".to_vec()];
    let server =
        ServerPolicy::without_client_auth(Versions::Both, vec![leaf.clone()], key, &alpn).unwrap();
    let client = ClientPolicy::new(version, Hostnames::Exact, &[ca], &alpn).unwrap();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let address = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        let tcp = TcpStream::connect(address).await.unwrap();
        client.upgrade(tcp, hostname).await
    });
    let (tcp, _) = listener.accept().await.unwrap();
    let accepted = server.upgrade(tcp).await;
    let connected = task.await.unwrap();
    if hostname != "localhost" {
        let Err(UpgradeError::Io(error)) = connected else {
            panic!("wrong host must fail certificate verification");
        };
        assert!(matches!(
            error.get_ref().and_then(|e| e.downcast_ref::<Error>()),
            Some(Error::InvalidCertificate(
                CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. }
            ))
        ));
        assert!(accepted.is_err());
        return;
    }
    let client = connected.unwrap();
    let server = accepted.unwrap();
    for side in [&client, &server] {
        assert_eq!(side.version(), Some(protocol));
        assert_eq!(side.alpn().as_deref(), Some(&b"h2"[..]));
    }
    assert_eq!(client.certificate().as_deref(), Some(leaf.as_ref()));
    assert_eq!(server.server_name().as_deref(), Some(hostname));
    client.send(b"ping").await.unwrap();
    assert_eq!(server.recv(4).await.unwrap().unwrap(), b"ping");
    server.send(b"pong").await.unwrap();
    assert_eq!(client.recv(4).await.unwrap().unwrap(), b"pong");
}

fn main() {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            for (version, protocol) in [
                (Versions::Tls12, ProtocolVersion::TLSv1_2),
                (Versions::Tls13, ProtocolVersion::TLSv1_3),
            ] {
                for hostname in ["localhost", "wrong.example.test"] {
                    tokio::time::timeout(
                        Duration::from_secs(60),
                        exchange(version, protocol, hostname),
                    )
                    .await
                    .unwrap();
                }
            }
        });
    println!("TLS 1.2 and 1.3 verified hostname, ALPN and data");
}
