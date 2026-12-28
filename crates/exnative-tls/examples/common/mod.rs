use exnative_tls::UpgradeError;
use std::{io, net::TcpStream, time::Duration};

pub fn on_tokio(
    tcp: TcpStream,
    operation: impl AsyncFnOnce(tokio::net::TcpStream) -> Result<(), UpgradeError>,
) -> io::Result<()> {
    tcp.set_nonblocking(true).unwrap();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let tcp = tokio::net::TcpStream::from_std(tcp).unwrap();
            match tokio::time::timeout(Duration::from_secs(15), operation(tcp))
                .await
                .unwrap()
            {
                Ok(()) => Ok(()),
                Err(UpgradeError::Io(err)) => Err(err),
                Err(UpgradeError::Policy(err)) => panic!("unexpected configuration error: {err:?}"),
            }
        })
}
