use std::task::{Context, ready};

use super::socket_runtime::{ActiveSocket, Delivery, has_turn};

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
    /// makes the socket active returns. The end of a connection that a read or
    /// a send has found does too.
    fn start(&self, delivery: &mut TcpDelivery, options: SocketOptions, is_new: bool) {
        if options.was_activated
            && let Some(error) = self.take_end()
        {
            return self.end_active(delivery, error, None);
        }
        if !is_new || delivery.is_waiting() {
            return;
        }
        let has_tried = has_turn();
        if !has_tried || self.poll_deliver(delivery, None) != Poll::Ready(false) {
            delivery.wait(|number| self.clone().deliver_all(number, has_tried));
        }
    }
}

impl TcpSocket {
    /// Sends the owner all that arrives until the socket closes or is passive.
    async fn deliver_all(self, number: u64, mut has_tried: bool) {
        poll_fn(|context| {
            loop {
                let mut delivery = lock(&self.0.delivery);
                if !delivery.is_current(number) {
                    return Poll::Ready(());
                }
                let context = mem::replace(&mut has_tried, true).then_some(&mut *context);
                let tried = context.is_some();
                match self.poll_deliver(&mut delivery, context) {
                    Poll::Ready(false) => return Poll::Ready(()),
                    Poll::Pending if tried => return Poll::Pending,
                    Poll::Ready(true) | Poll::Pending => {}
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
    ) -> Poll<bool> {
        let Ok(connection) = self.connection(Operation::Port) else {
            delivery.stop();
            return Poll::Ready(false);
        };
        let waits = context.is_some();
        let found = match context {
            Some(context) => ready!(connection.stream.poll_read_ready(context)).and_then(|()| {
                let read = || self.read_once(&connection, true);
                connection.stream.try_io(Interest::READABLE, read)
            }),
            None => self.read_once(&connection, true),
        };
        let error = match found {
            Ok(Some(Found::Bytes(bytes))) => {
                let (goes_on, is_spent) = lock(&self.0.options).count_message();
                if !goes_on {
                    delivery.stop();
                }
                delivery.send(self, TcpEvent::Data(bytes));
                if is_spent {
                    delivery.send(self, TcpEvent::Passive);
                }
                return Poll::Ready(goes_on);
            }
            Ok(Some(Found::More)) => return Poll::Ready(true),
            Ok(Some(Found::End)) => None,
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
            Err(error) => Some(error),
        };
        let error = self.finish_reads(&connection, error);
        self.end_active(delivery, error, None);
        Poll::Ready(false)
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
