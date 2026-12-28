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

async fn unread_response(version: Versions, waiting: bool) {
    let (client, server) = pair(version).await;
    server.send(b"413").await.unwrap();
    assert_eq!(client.recv(3).await.unwrap().unwrap(), b"413");
    let data: Vec<_> = (0..100_000).map(|i| (i % 251) as u8).collect();
    let mut read = pin!(client.recv(data.len()));
    if waiting {
        poll_fn(|cx| {
            assert!(read.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
    }
    // A separate record ensures none of the response body has been
    // decrypted when sending fails.
    server.send(&data).await.unwrap();
    drop(server);
    let chunk = vec![0; 64 * 1024];
    while client.send(&chunk).await.is_ok() {}
    assert_eq!(read.await.unwrap().unwrap(), data);
}

async fn ownership(version: Versions) {
    use exnative_tls::SocketPool;
    let pool = SocketPool::new(1).unwrap();
    let slot = pool.reserve().unwrap();
    assert!(pool.reserve().is_none());
    let (client, server) = pair(version).await;
    let owner = slot.attach(server).unwrap();
    let socket = owner.socket();
    assert!(socket == owner.socket());
    socket.send(b"ok").await.unwrap();
    let mut read = pin!(socket.recv(1));
    poll_fn(|cx| {
        assert!(read.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    })
    .await;
    // Ownership moves independently of the socket handle.
    let owner = tokio::spawn(async move { owner }).await.unwrap();
    assert!(!socket.is_closed());
    drop(owner);
    assert!(socket.is_closed());
    assert_eq!(read.await.unwrap(), None);
    socket.close();
    assert_eq!(
        socket.send(b"after").await.unwrap_err().kind(),
        ErrorKind::BrokenPipe
    );
    assert_eq!(client.recv(2).await.unwrap().unwrap(), b"ok");
    assert_eq!(client.recv(0).await.unwrap(), None);
    assert!(pool.reserve().is_none());
    let mut finish = pin!(pool.finish());
    poll_fn(|cx| {
        assert!(finish.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    })
    .await;
    drop(client);
    finish.await;
}

async fn peer_close(version: Versions, clean: bool) {
    let pool = exnative_tls::SocketPool::new(1).unwrap();
    let (client, server) = pair(version).await;
    let owner = pool.reserve().unwrap().attach(server).unwrap();
    let socket = owner.socket();
    // Reject an invalid length without closing the stream.
    assert_eq!(
        socket.recv(usize::MAX).await.unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
    assert!(!socket.is_closed());
    if clean {
        let closing = tokio::spawn(client.close());
        assert_eq!(socket.recv(0).await.unwrap(), None);
        closing.await.unwrap().unwrap();
    } else {
        drop(client);
        assert_eq!(
            socket.recv(0).await.unwrap_err().kind(),
            ErrorKind::UnexpectedEof
        );
    }
    assert!(socket.is_closed());
    pool.finish().await;
    assert!(pool.reserve().is_some());
    // The owner and all copies still exist when the slot becomes free.
    owner.socket().close();
}

async fn close_while_sending(version: Versions, reads: bool) {
    // The stall has no reader and must hit its deadline. For delivery,
    // put the deadline beyond the outer hang guard. Neither outcome
    // depends on how fast the worker transfers data.
    let grace = if reads {
        Duration::from_secs(120)
    } else {
        Duration::ZERO
    };
    let pool = exnative_tls::SocketPool::new(1)
        .unwrap()
        .with_close_grace(grace);
    let (client, server) = pair(version).await;
    let owner = pool.reserve().unwrap().attach(server).unwrap();
    let socket = owner.socket();
    let payload = vec![43; 30_000_000];
    let writer = socket.clone();
    let send = tokio::spawn(async move { writer.send(&payload).await });
    // Receiving a byte proves the send has actually started.
    assert_eq!(client.recv(1).await.unwrap().unwrap(), [43]);
    assert!(!send.is_finished());
    if reads {
        socket.close();
    } else {
        drop(owner);
    }
    // Neither operation may join a lock queue after local close.
    let mut after_read = pin!(socket.recv(0));
    let mut after_write = pin!(socket.send(b"late"));
    poll_fn(|cx| {
        assert!(matches!(after_read.as_mut().poll(cx), Poll::Ready(Ok(None))));
        assert!(matches!(after_write.as_mut().poll(cx), Poll::Ready(Err(err)) if err.kind() == ErrorKind::BrokenPipe));
        Poll::Ready(())
    }).await;
    if reads {
        let count = 29_999_999;
        let receiving = tokio::spawn(async move {
            let result = client.recv(count).await.unwrap().unwrap();
            assert_eq!(client.recv(0).await.unwrap(), None);
            result
        });
        send.await.unwrap().unwrap();
        let rest = receiving.await.unwrap();
        assert_eq!(rest.len(), count);
        assert!(rest.iter().all(|&byte| byte == 43));
    } else {
        assert_eq!(send.await.unwrap().unwrap_err().kind(), ErrorKind::TimedOut);
        pool.finish().await;
        assert!(pool.reserve().is_some());
        drop(client);
    }
    pool.finish().await;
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
                    unread_response(version, false).await;
                    unread_response(version, true).await;
                    ownership(version).await;
                    peer_close(version, true).await;
                    peer_close(version, false).await;
                    close_while_sending(version, true).await;
                    close_while_sending(version, false).await;
                })
                .await
                .unwrap();
            }
        });
}
