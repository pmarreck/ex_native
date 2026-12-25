use std::collections::HashMap;
use std::sync::Mutex;

/// A handle to a socket that a process owns. Its copies are the same socket.
pub trait OwnedSocket: Clone {
    /// A number that no other open socket has.
    fn id(&self) -> usize;
    /// Whether the program closed the socket, or its owner exited. One that a
    /// connection's end disconnected still has an owner.
    fn is_closed(&self) -> bool;
    fn close(&self);
    fn traffic(&self) -> &Mutex<Traffic>;
    /// Runs an operation on the options that OTP keeps, and on the system's
    /// socket unless it is gone.
    fn with_options<T>(
        &self,
        operation: impl FnOnce(&mut SocketOptions, Option<&SockRef<'_>>) -> T,
    ) -> T;
    /// The same for an operation that may change whether the socket is active.
    fn change_options<T>(
        &self,
        operation: impl FnOnce(&mut SocketOptions, Option<&SockRef<'_>>) -> T,
    ) -> T {
        self.with_options(operation)
    }
}

/// The open sockets of a process, which close when it exits.
pub struct Sockets<S: OwnedSocket>(HashMap<usize, S>);

impl<S: OwnedSocket> Default for Sockets<S> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<S: OwnedSocket> Sockets<S> {
    pub fn insert(&mut self, socket: S) {
        if self.0.len() == self.0.capacity() {
            self.0.retain(|_, socket| !socket.is_closed());
        }
        self.0.insert(socket.id(), socket);
    }

    pub fn remove_socket(&mut self, socket: &S) {
        self.0.remove(&socket.id());
    }

    pub fn has_socket(&self, socket: &S) -> bool {
        self.0.contains_key(&socket.id())
    }
}

impl<S: OwnedSocket> Drop for Sockets<S> {
    fn drop(&mut self) {
        for socket in self.0.values() {
            socket.close();
        }
    }
}
