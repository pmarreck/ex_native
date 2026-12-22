#[cfg(any(feature = "tcp", feature = "udp"))]
use super::socket_runtime::{OwnedSocket, Sockets};

#[cfg(any(feature = "tcp", feature = "udp"))]
impl<M, R: ExitReason, D: Default> Actor<M, R, D> {
    #[cfg(feature = "tcp")]
    pub fn retain_tcp(&self, socket: &super::tcp_runtime::TcpSocket) {
        self.retain_socket(socket, |record| &mut record.tcp);
    }

    #[cfg(feature = "udp")]
    pub fn retain_udp(&self, socket: &super::udp_runtime::UdpSocket) {
        self.retain_socket(socket, |record| &mut record.udp);
    }

    #[cfg(feature = "tcp")]
    pub fn give_tcp(
        &self,
        socket: &super::tcp_runtime::TcpSocket,
        target: ActorId,
    ) -> Result<(), &'static str> {
        self.give_socket(socket, target, |record| &mut record.tcp)
    }

    #[cfg(feature = "udp")]
    pub fn give_udp(
        &self,
        socket: &super::udp_runtime::UdpSocket,
        target: ActorId,
    ) -> Result<(), &'static str> {
        self.give_socket(socket, target, |record| &mut record.udp)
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
    /// name its present owner, and only the owner may name another one.
    fn give_socket<S: OwnedSocket>(
        &self,
        socket: &S,
        target: ActorId,
        sockets: fn(&mut ProcessRecord<M, R>) -> &mut Sockets<S>,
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
        if receiver.is_some_and(|sockets| sockets.contains(socket)) {
            return Ok(());
        }
        let giver = tasks.endpoints.get_mut(&self.pid().process).map(sockets);
        let giver = giver.filter(|sockets| sockets.contains(socket));
        let giver = giver.ok_or("not_owner")?;
        if !is_alive {
            return Err("badarg");
        }
        giver.remove(socket);
        let receiver = tasks.endpoints.get_mut(&target.process).map(sockets);
        receiver.ok_or("badarg")?.insert(socket.clone());
        Ok(())
    }
}
