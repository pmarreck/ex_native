use super::socket_runtime::ActiveSocket;

/// How a program represents the messages of its active sockets of one kind.
pub struct SocketMessages<S: ActiveSocket, M> {
    pub message: fn(&S, S::Event) -> M,
    /// The first element of a tuple whose second one is the socket, and how
    /// many it has.
    pub tag: fn(&M, &S) -> Option<(&'static str, usize)>,
}

impl<S: ActiveSocket, M> Clone for SocketMessages<S, M> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S: ActiveSocket, M> Copy for SocketMessages<S, M> {}

impl<S: ActiveSocket, M: Send + 'static> SocketMessages<S, M> {
    fn owner(self, endpoint: &Pid<M>) -> super::socket_runtime::Owner<S, S::Event> {
        let endpoint = endpoint.clone();
        Box::new(move |socket, event| endpoint.post_message((self.message)(socket, event)))
    }

    /// Whether OTP moves a message along when the socket changes hands.
    fn moves(self, message: &M, socket: &S) -> bool {
        matches!(
            (self.tag)(message, socket),
            Some(("tcp", 3) | ("tcp_closed", 2) | ("udp", 5))
        )
    }

    fn is_end(self, message: &M, socket: &S) -> bool {
        (self.tag)(message, socket) == Some(("tcp_closed", 2))
    }
}

impl<M: Send + 'static, R: ExitReason, D: Default> Actor<M, R, D> {
    #[cfg(feature = "tcp")]
    pub fn own_tcp(
        &self,
        socket: &super::tcp_runtime::TcpSocket,
        messages: SocketMessages<super::tcp_runtime::TcpSocket, M>,
    ) {
        self.retain_socket(socket, |record| &mut record.tcp);
        socket.own(messages.owner(&self.endpoint));
    }

    #[cfg(feature = "udp")]
    pub fn own_udp(
        &self,
        socket: &super::udp_runtime::UdpSocket,
        messages: SocketMessages<super::udp_runtime::UdpSocket, M>,
    ) {
        self.retain_socket(socket, |record| &mut record.udp);
        socket.own(messages.owner(&self.endpoint));
    }

    #[cfg(feature = "tcp")]
    pub fn hand_over_tcp(
        &self,
        socket: &super::tcp_runtime::TcpSocket,
        target: ActorId,
        messages: SocketMessages<super::tcp_runtime::TcpSocket, M>,
    ) -> Result<(), &'static str> {
        self.hand_over(socket, target, messages, |record| &mut record.tcp)
    }

    #[cfg(feature = "udp")]
    pub fn hand_over_udp(
        &self,
        socket: &super::udp_runtime::UdpSocket,
        target: ActorId,
        messages: SocketMessages<super::udp_runtime::UdpSocket, M>,
    ) -> Result<(), &'static str> {
        self.hand_over(socket, target, messages, |record| &mut record.udp)
    }

    /// As in OTP, the data that the socket has sent moves along, and a process
    /// that has exited leaves the socket passive. So does the end of the
    /// connection, which also leaves it with the process that was told of it.
    fn hand_over<S: ActiveSocket>(
        &self,
        socket: &S,
        target: ActorId,
        messages: SocketMessages<S, M>,
        sockets: fn(&mut ProcessRecord<M, R>) -> &mut Sockets<S>,
    ) -> Result<(), &'static str> {
        // One that came by an alias counts too, unless that is revoked.
        #[cfg(feature = "actor-aliases")]
        self.retire_reply_monitors(self.endpoint.admit_pending());
        self.give_socket(
            socket,
            target,
            sockets,
            |receiver| {
                let active = socket.pause();
                let mut has_ended = false;
                for message in self
                    .endpoint
                    .take_all(|message| messages.moves(message, socket))
                {
                    has_ended |= messages.is_end(&message, socket);
                    if let Some(receiver) = receiver {
                        receiver.post_message(message);
                    }
                }
                (!has_ended).then_some(active)
            },
            |active, receiver| socket.resume(active, messages.owner(receiver)),
        )
    }

    /// Closes a socket and, as in OTP, forgets that its connection ended before.
    #[cfg(feature = "tcp")]
    pub async fn close_tcp(
        &self,
        socket: &super::tcp_runtime::TcpSocket,
        messages: SocketMessages<super::tcp_runtime::TcpSocket, M>,
    ) {
        socket.close_after_output().await;
        self.flush_monitor(|message| messages.is_end(message, socket));
    }
}

impl<M> Pid<M> {
    /// Takes the messages that the predicate selects out of the mailbox, in
    /// the order that a receive finds them. One that came by an
    /// alias and has not been admitted yet stays.
    fn take_all(&self, mut predicate: impl FnMut(&M) -> bool) -> Vec<M> {
        let Some(mailbox) = self.mailbox.upgrade() else {
            return Vec::new();
        };
        let mut guard = mailbox.queue.lock().unwrap();
        let Some(queue) = guard.as_mut() else {
            return Vec::new();
        };
        #[cfg(not(feature = "actor-aliases"))]
        let lanes = [queue];
        #[cfg(feature = "actor-aliases")]
        let lanes = {
            let [first, second] = &mut queue.ready;
            [first, second, &mut queue.pending]
        };
        let mut taken = Vec::new();
        for lane in lanes {
            for message in std::mem::take(lane) {
                #[cfg(feature = "actor-aliases")]
                let is_plain = message.alias.is_none() && message.monitor.is_none();
                #[cfg(not(feature = "actor-aliases"))]
                let is_plain = true;
                if is_plain && predicate(&message.value) {
                    taken.push(message.value);
                } else {
                    lane.push_back(message);
                }
            }
        }
        taken
    }
}
