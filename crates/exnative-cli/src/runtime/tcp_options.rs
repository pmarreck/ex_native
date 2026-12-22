use super::socket_runtime::{OptionName, OptionValue, OwnedSocket, SocketOptions, Traffic, Unsent};

/// The options of a call that makes a socket, each of them once.
type GivenOptions<'a> = &'a [(OptionName, OptionValue)];

fn open(address: SocketAddr, given: GivenOptions<'_>) -> io::Result<(TokioSocket, SocketOptions)> {
    let socket = match address {
        SocketAddr::V4(_) => TokioSocket::new_v4()?,
        SocketAddr::V6(_) => TokioSocket::new_v6()?,
    };
    let options = SocketOptions::new(false, given, &SockRef::from(&socket));
    Ok((socket, options))
}

impl TcpSocket {
    /// Not every system gives them to the sockets that a listener accepts.
    fn copy_system_options(&self, listener: &Self) {
        use OptionName::{KeepAlive, Linger, NoDelay, ReuseAddress};
        let names = [NoDelay, KeepAlive, Linger, ReuseAddress];
        let values = listener
            .with_options(|options, system| names.map(|name| (name, options.get(name, system))));
        self.with_options(|options, system| {
            for (name, value) in values {
                if let Some(value) = value {
                    options.set(name, value, system);
                }
            }
        });
    }
}

impl Connection {
    /// Ends the connection. The system does the rest once nothing uses the
    /// stream any more.
    fn disconnect(&self) {
        let socket = SockRef::from(&self.stream);
        match socket.linger() {
            // It drops what it has not sent, and resets the connection instead
            // of finishing it.
            Ok(Some(Duration::ZERO)) => return,
            // It would block the thread that closes the socket until the peer
            // has everything, and other processes with it. Without lingering it
            // sends the same, but in the background.
            Ok(Some(_)) => drop(socket.set_linger(None)),
            _ => {}
        }
        let _ = socket.shutdown(Shutdown::Both);
    }
}

impl OwnedSocket for TcpSocket {
    fn id(&self) -> usize {
        Arc::as_ptr(&self.0).addr()
    }

    fn is_closed(&self) -> bool {
        matches!(*lock(&self.0.state), State::Closed)
    }

    fn close(&self) {
        TcpSocket::close(self);
    }

    fn traffic(&self) -> &Mutex<Traffic> {
        &self.0.traffic
    }

    fn with_options<T>(
        &self,
        operation: impl FnOnce(&mut SocketOptions, Option<&SockRef<'_>>) -> T,
    ) -> T {
        let state = lock(&self.0.state);
        let system = match &*state {
            State::Listening(listener) => Some(SockRef::from(&**listener)),
            State::Connected(connection) => Some(SockRef::from(&connection.stream)),
            State::Disconnected { .. } | State::Closed => None,
        };
        operation(&mut lock(&self.0.options), system.as_ref())
    }

    #[cfg(feature = "active-sockets")]
    fn change_options<T>(
        &self,
        operation: impl FnOnce(&mut SocketOptions, Option<&SockRef<'_>>) -> T,
    ) -> T {
        self.change_active(operation)
    }
}
