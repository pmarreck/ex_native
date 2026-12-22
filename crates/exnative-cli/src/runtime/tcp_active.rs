use std::task::{Context, ready};

use super::socket_runtime::{Active, ActiveSocket, Delivery, has_turn};

/// What an active socket tells its owner.
pub enum TcpEvent {
    Data(Vec<u8>),
    Passive,
    Closed,
    Error(TcpError),
}

type TcpDelivery = Delivery<TcpSocket, TcpEvent>;

impl ActiveSocket for TcpSocket {
    type Event = TcpEvent;
    const PASSIVE: TcpEvent = TcpEvent::Passive;

    fn delivery(&self) -> &Mutex<TcpDelivery> {
        &self.0.delivery
    }

    /// As in OTP, bytes that are there already arrive before the call that
    /// makes the socket active or changes its packet type returns. The end of a
    /// connection that a read or a send has found does too.
    fn start(&self, delivery: &mut TcpDelivery, options: SocketOptions, before: SocketOptions) {
        if options.was_activated
            && let Some(error) = self.take_end()
        {
            return self.end_active(delivery, error, None);
        }
        let was_active = before.is_active();
        let has_new_type = options.rules.framing != before.rules.framing;
        // OTP refuses a packet at once only where it reads for the call.
        let mut refusal = if was_active || has_new_type || options.active == Active::Always {
            Refusal::WithMore
        } else {
            Refusal::AtOnce
        };
        if (!was_active || has_new_type)
            && let Ok(connection) = self.connection(Operation::Port)
        {
            match connection.take_buffered(&options.rules, was_active) {
                Some(Found::Packet(packet)) => {
                    if !self.deliver(delivery, &connection, packet, refusal) {
                        return;
                    }
                    refusal = Refusal::WithMore;
                }
                Some(Found::TooLong) if refusal == Refusal::AtOnce => {
                    let error = self.finish_reads(&connection, ReadEnd::TooLong);
                    return self.end_active(delivery, error, None);
                }
                _ => {}
            }
        }
        if delivery.is_waiting()
            || mem::discriminant(&before.active) == mem::discriminant(&options.active)
        {
            return;
        }
        let first = (!has_turn()).then_some(refusal);
        if first.is_some() || self.poll_deliver(delivery, None, refusal) != Poll::Ready(false) {
            delivery.wait(|number| self.clone().deliver_all(number, first));
        }
    }
}

impl Connection {
    /// Takes what a read has left behind. OTP forgets how long a packet is if the
    /// packet type changes while the socket is active.
    fn take_buffered(&self, rules: &PacketRules, forgets_length: bool) -> Option<Found> {
        let mut reader = lock(&self.reader);
        if forgets_length {
            reader.wanted = 0;
        }
        reader.take_ready(rules)
    }
}

impl TcpSocket {
    /// Sends the owner all that arrives until the socket closes or is passive.
    /// Tries once without waiting if that is still to do.
    async fn deliver_all(self, number: u64, mut first: Option<Refusal>) {
        poll_fn(|context| {
            loop {
                let mut delivery = lock(&self.0.delivery);
                if !delivery.is_current(number) {
                    return Poll::Ready(());
                }
                let found = match first.take() {
                    Some(refusal) => match self.poll_deliver(&mut delivery, None, refusal) {
                        Poll::Pending => continue,
                        found => found,
                    },
                    None => {
                        self.poll_deliver(&mut delivery, Some(&mut *context), Refusal::WithMore)
                    }
                };
                match found {
                    Poll::Ready(false) => return Poll::Ready(()),
                    Poll::Pending => return Poll::Pending,
                    Poll::Ready(true) => {}
                }
            }
        })
        .await;
    }

    /// Reads once, as soon as the system says that it can if there is a context
    /// to wait with, and sends the owner what that finds. Returns whether more
    /// may follow.
    fn poll_deliver(
        &self,
        delivery: &mut TcpDelivery,
        context: Option<&mut Context<'_>>,
        refusal: Refusal,
    ) -> Poll<bool> {
        let Ok(connection) = self.connection(Operation::Port) else {
            delivery.stop();
            return Poll::Ready(false);
        };
        let waits = context.is_some();
        let read = || self.read_once(&connection, true, refusal);
        let mut found = match context {
            Some(context) => ready!(connection.stream.poll_read_ready(context))
                .and_then(|()| connection.stream.try_io(Interest::READABLE, read)),
            None => read(),
        };
        // A read for the call that makes the socket active takes all that there
        // is of the first packet.
        while refusal == Refusal::AtOnce && matches!(found, Ok(Some(Found::More))) {
            found = read();
        }
        let end = match found {
            Ok(Some(Found::Packet(packet))) => {
                return Poll::Ready(self.deliver(delivery, &connection, packet, refusal));
            }
            Ok(Some(Found::More | Found::Short)) => return Poll::Ready(true),
            Ok(Some(Found::TooLong)) => ReadEnd::TooLong,
            Ok(Some(Found::End)) => ReadEnd::Closed,
            Ok(None) => {
                delivery.stop();
                return Poll::Ready(false);
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => return Poll::Ready(true),
            // The system was wrong, or there is no context to wait with.
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                return if waits {
                    Poll::Ready(true)
                } else {
                    Poll::Pending
                };
            }
            Err(error) => ReadEnd::Failed(error),
        };
        let error = self.finish_reads(&connection, end);
        self.end_active(delivery, error, None);
        Poll::Ready(false)
    }

    /// Sends the owner a packet and all that have arrived with it, for as long as
    /// the socket is active. Returns whether more may follow.
    fn deliver(
        &self,
        delivery: &mut TcpDelivery,
        connection: &Connection,
        mut packet: Packet,
        refusal: Refusal,
    ) -> bool {
        loop {
            let (goes_on, is_spent, rules) = {
                let mut options = lock(&self.0.options);
                let (goes_on, is_spent) = options.count_message();
                (goes_on, is_spent, options.rules)
            };
            if !goes_on {
                delivery.stop();
            }
            delivery.send(self, TcpEvent::Data(self.receive(packet)));
            if is_spent {
                delivery.send(self, TcpEvent::Passive);
            }
            if !goes_on {
                return false;
            }
            packet = match lock(&connection.reader).take_ready(&rules) {
                Some(Found::Packet(packet)) => packet,
                // OTP then waits for nothing until the program changes :active.
                Some(Found::TooLong) if refusal == Refusal::AtOnce => {
                    delivery.stop();
                    return false;
                }
                _ => return true,
            };
        }
    }

    /// Tells the owner, once, that the connection ended, and before that why if
    /// it was an error. As in OTP, the socket closes then unless the program
    /// set :exit_on_close to false. It goes on from `next` in that case.
    fn end_active(&self, delivery: &mut TcpDelivery, error: TcpError, next: Option<State>) {
        let closes = lock(&self.0.options).exit_on_close;
        let next = if closes { Some(State::Closed) } else { next };
        delivery.stop();
        // Whoever gets the message finds the socket as it is from then on.
        if next.is_some_and(|next| self.detach(next, Operation::Write).is_err()) {
            return;
        }
        if error != TcpError::Closed {
            delivery.send(self, TcpEvent::Error(error));
        }
        if !mem::replace(&mut delivery.told_end, true) {
            delivery.send(self, TcpEvent::Closed);
        }
        if closes {
            delivery.close();
        }
    }

    /// How the connection ended, if it did so without closing the socket.
    fn take_end(&self) -> Option<TcpError> {
        match &mut *lock(&self.0.state) {
            State::Disconnected { reset, .. } => Some(if mem::take(reset) {
                TcpError::ConnectionReset
            } else {
                TcpError::Closed
            }),
            _ => None,
        }
    }
}
