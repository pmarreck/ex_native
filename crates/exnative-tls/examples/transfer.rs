//! Exercise partial reads, backpressure and close on a single worker.
#![forbid(unsafe_code)]
use exnative_tls::{ClientPolicy, Hostnames, ServerPolicy, TlsStream, Versions};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
use std::future::poll_fn;
use std::io::ErrorKind;
use std::net::Ipv4Addr;
use std::pin::pin;
use std::task::Poll;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};

async fn pair(version: Versions) -> (TlsStream, TlsStream) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        let ca = CertificateDer::from_pem_file("ca.pem").unwrap();
        let client = ClientPolicy::new(version, Hostnames::Exact, &[ca], &[]).unwrap();
        let socket = TcpStream::connect(port).await.unwrap();
        client.upgrade(socket, "localhost").await.unwrap()
    });
    let server = ServerPolicy::without_client_auth(
        Versions::Both,
        vec![CertificateDer::from_pem_file("server.pem").unwrap()],
        PrivateKeyDer::from_pem_file("server.key").unwrap(),
        &[],
    )
    .unwrap();
    let (socket, _) = listener.accept().await.unwrap();
    let server = server.upgrade(socket).await.unwrap();
    let client = task.await.unwrap();
    assert_eq!(client.alpn(), None);
    assert_eq!(server.alpn(), None);
    assert_eq!(client.version(), server.version());
    (client, server)
}

async fn exercise(version: Versions) {
    let (client, server) = pair(version).await;
    server.send(b"ab").await.unwrap();
    assert_eq!(client.recv(1).await.unwrap().unwrap(), b"a");
    // The server has sent only one of the two remaining bytes. Poll once
    // and drop the pending future without a timer or scheduling assumption.
    {
        let mut read = pin!(client.recv(2));
        poll_fn(|cx| {
            assert!(read.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
    }
    server.send(b"c").await.unwrap();
    assert_eq!(client.recv(2).await.unwrap().unwrap(), b"bc");
    assert_eq!(
        client.recv(usize::MAX).await.unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
    let data: Vec<u8> = (0..4_194_307).map(|i| (i % 251) as u8).collect();
    let count = data.len();
    let task = tokio::spawn(async move {
        let received = server.recv(count).await.unwrap().unwrap();
        assert_eq!(server.recv(0).await.unwrap(), None);
        received
    });
    client.send(&data).await.unwrap();
    client.close().await.unwrap();
    assert_eq!(task.await.unwrap(), data);

    let (client, server) = pair(version).await;
    server.send(b"end").await.unwrap();
    drop(server);
    assert_eq!(client.recv(3).await.unwrap().unwrap(), b"end");
    assert_eq!(
        client.recv(0).await.unwrap_err().kind(),
        ErrorKind::UnexpectedEof
    );
    assert_eq!(
        client.send(b"no").await.unwrap_err().kind(),
        ErrorKind::BrokenPipe
    );
}

async fn duplex(version: Versions) {
    async fn exchange(stream: TlsStream, ours: u8, theirs: u8) {
        const SIZE: usize = 20_000_000;
        let shared = std::sync::Arc::new(stream);
        let writer = shared.clone();
        let sending = tokio::spawn(async move {
            writer.send(&vec![ours; SIZE]).await.unwrap();
        });
        let received = shared.recv(SIZE).await.unwrap().unwrap();
        assert!(received.len() == SIZE && received.iter().all(|&b| b == theirs));
        sending.await.unwrap();
        std::sync::Arc::into_inner(shared)
            .unwrap()
            .close()
            .await
            .unwrap();
    }
    let (client, server) = pair(version).await;
    let task = tokio::spawn(exchange(client, 11, 13));
    exchange(server, 13, 11).await;
    task.await.unwrap();
}

async fn early_response(version: Versions) {
    let (client, server) = pair(version).await;
    server.send(b"413 rejected").await.unwrap();
    // Make delivery deterministic before triggering the write failure.
    assert_eq!(client.recv(3).await.unwrap().unwrap(), b"413");
    drop(server);
    let chunk = vec![0; 64 * 1024];
    while client.send(&chunk).await.is_ok() {}
    assert_eq!(
        client.send(b"retry").await.unwrap_err().kind(),
        ErrorKind::BrokenPipe
    );
    assert_eq!(client.recv(9).await.unwrap().unwrap(), b" rejected");
}

async fn shutdown(version: Versions) {
    let (client, server) = pair(version).await;
    server.send(b"short").await.unwrap();
    let closing = tokio::spawn(server.close());
    assert_eq!(client.recv(10).await.unwrap(), None);
    assert_eq!(client.recv(0).await.unwrap(), None);
    // Even after the client received close_notify the server must not
    // drop its read side while the client still holds the connection.
    assert!(!closing.is_finished());
    drop(client);
    closing.await.unwrap().unwrap();

    let (client, server) = pair(version).await;
    let task = tokio::spawn(async move {
        client.send(b"ping").await.unwrap();
        client.send(&vec![42; 3_000_000]).await.unwrap();
        assert_eq!(client.recv(4).await.unwrap().unwrap(), b"pong");
        assert_eq!(client.recv(0).await.unwrap(), None);
    });
    assert_eq!(server.recv(4).await.unwrap().unwrap(), b"ping");
    server.send(b"pong").await.unwrap();
    server.close().await.unwrap();
    task.await.unwrap();
}

fn main() {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            for version in [Versions::Tls12, Versions::Tls13, Versions::Both] {
                tokio::time::timeout(Duration::from_secs(60), async {
                    exercise(version).await;
                    duplex(version).await;
                    shutdown(version).await;
                    early_response(version).await;
                })
                .await
                .unwrap();
            }
        });
}
