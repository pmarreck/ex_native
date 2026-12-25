#[cfg(any(feature = "tcp", feature = "udp"))]
use super::socket_runtime::{OwnedSocket, Sockets};

#[cfg(any(feature = "tcp", feature = "udp"))]
impl<M, R: ExitReason, D: Default> Actor<M, R, D> {
    #[cfg(all(feature = "tcp", not(feature = "active-sockets")))]
    pub fn retain_tcp(&self, socket: &super::tcp_runtime::TcpSocket) {
        self.retain_socket(socket, |record| &mut record.tcp);
    }

    #[cfg(all(feature = "udp", not(feature = "active-sockets")))]
    pub fn retain_udp(&self, socket: &super::udp_runtime::UdpSocket) {
        self.retain_socket(socket, |record| &mut record.udp);
    }

    #[cfg(all(feature = "tcp", not(feature = "active-sockets")))]
    pub fn give_tcp(
        &self,
        socket: &super::tcp_runtime::TcpSocket,
        target: ActorId,
    ) -> Result<(), &'static str> {
        self.give_socket(
            socket,
            target,
            |record| &mut record.tcp,
            |_| Some(()),
            |(), _| {},
        )
    }

    #[cfg(all(feature = "udp", not(feature = "active-sockets")))]
    pub fn give_udp(
        &self,
        socket: &super::udp_runtime::UdpSocket,
        target: ActorId,
    ) -> Result<(), &'static str> {
        self.give_socket(
            socket,
            target,
            |record| &mut record.udp,
            |_| Some(()),
            |(), _| {},
        )
    }

    #[cfg(all(feature = "tcp", feature = "send-file"))]
    pub fn check_tcp_owner(
        &self,
        socket: &super::tcp_runtime::TcpSocket,
    ) -> Result<(), &'static str> {
        self.check_socket_owner(socket, |record| &mut record.tcp)
    }

    #[cfg(all(feature = "udp", feature = "send-file"))]
    pub fn check_udp_owner(
        &self,
        socket: &super::udp_runtime::UdpSocket,
    ) -> Result<(), &'static str> {
        self.check_socket_owner(socket, |record| &mut record.udp)
    }

    /// Whether the socket is open and this process its owner, or what OTP answers
    /// to a process that sends a file otherwise.
    #[cfg(feature = "send-file")]
    fn check_socket_owner<S: OwnedSocket>(
        &self,
        socket: &S,
        sockets: fn(&mut ProcessRecord<M, R>) -> &mut Sockets<S>,
    ) -> Result<(), &'static str> {
        if socket.is_closed() {
            return Err("einval");
        }
        let mut tasks = self.system.tasks.lock().unwrap();
        let record = tasks.endpoints.get_mut(&self.pid().process).map(sockets);
        if record.is_some_and(|sockets| sockets.has_socket(socket)) {
            Ok(())
        } else {
            Err("not_owner")
        }
    }

    fn retain_socket<S: OwnedSocket>(
        &self,
        socket: &S,
        sockets: fn(&mut ProcessRecord<M, R>) -> &mut Sockets<S>,
    ) {
        let mut tasks = self.system.tasks.lock().unwrap();
        let record = tasks.endpoints.get_mut(&self.pid().process);
        sockets(record.expect("process that makes a socket is running")).insert(socket.clone());
    }

    /// Makes another process the owner of a socket. As in OTP, any process may
    /// name its present owner, and only the owner may name another one. `leave`
    /// ends what the socket does for its owner, given the endpoint of the next
    /// one if that is alive. If it returns None, the socket stays. `enter` goes
    /// on with the result for the next owner.
    fn give_socket<S: OwnedSocket, T>(
        &self,
        socket: &S,
        target: ActorId,
        sockets: fn(&mut ProcessRecord<M, R>) -> &mut Sockets<S>,
        leave: impl FnOnce(Option<&Pid<M>>) -> Option<T>,
        enter: impl FnOnce(T, &Pid<M>),
    ) -> Result<(), &'static str> {
        if socket.is_closed() {
            return Err("closed");
        }
        // An owner that exits closes its sockets under this lock too.
        let mut tasks = self.system.tasks.lock().unwrap();
        let is_local = target.runtime == self.system.identity;
        let receiver = tasks.endpoints.get_mut(&target.process);
        let receiver = receiver.filter(|_| is_local).map(sockets);
        let is_alive = receiver.is_some();
        if receiver.is_some_and(|sockets| sockets.has_socket(socket)) {
            return Ok(());
        }
        let giver = tasks.endpoints.get_mut(&self.pid().process).map(sockets);
        if !giver.is_some_and(|sockets| sockets.has_socket(socket)) {
            return Err("not_owner");
        }
        let receiver = tasks.endpoints.get(&target.process);
        let receiver = receiver.filter(|_| is_alive).map(|record| &record.endpoint);
        let Some(left) = leave(receiver) else {
            return Ok(());
        };
        let receiver = receiver.cloned().ok_or("badarg")?;
        if let Some(giver) = tasks.endpoints.get_mut(&self.pid().process) {
            sockets(giver).remove_socket(socket);
        }
        if let Some(target) = tasks.endpoints.get_mut(&target.process) {
            sockets(target).insert(socket.clone());
        }
        enter(left, &receiver);
        Ok(())
    }
}
