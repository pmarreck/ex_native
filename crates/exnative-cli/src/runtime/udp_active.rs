use std::mem;

use super::socket_runtime::{ActiveSocket, Delivery, has_turn};

/// What an active socket tells its owner.
pub enum UdpEvent {
    Data(SocketAddr, Vec<u8>),
    Passive,
    Error(UdpError),
}

type UdpDelivery = Delivery<UdpSocket, UdpEvent>;

impl ActiveSocket for UdpSocket {
    type Event = UdpEvent;
    const PASSIVE: UdpEvent = UdpEvent::Passive;

    fn delivery(&self) -> &Mutex<UdpDelivery> {
        &self.0.delivery
    }

    fn start(&self, delivery: &mut UdpDelivery, _: SocketOptions, _: SocketOptions) {
        if delivery.is_waiting() {
            return;
        }
        let has_tried = has_turn();
        if !has_tried || self.poll_deliver(delivery, None) != Poll::Ready(false) {
            delivery.wait(|number| self.clone().deliver_all(number, has_tried));
        }
    }
}

impl UdpSocket {
    /// Sends the owner all packets until the socket closes or is passive.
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

    /// Takes a packet, waiting for one if there is a context to wait with, and
    /// sends it to the owner. Returns whether more may follow.
    fn poll_deliver(
        &self,
        delivery: &mut UdpDelivery,
        context: Option<&mut Context<'_>>,
    ) -> Poll<bool> {
        let found = {
            let fd = lock(&self.0.fd);
            let Some(fd) = fd.as_ref().filter(|_| self.is_active()) else {
                delivery.stop();
                return Poll::Ready(false);
            };
            match context {
                Some(context) => {
                    ready!(fd.poll_io(context, Direction::Read, |socket| self.receive(socket)))
                }
                None => match self.receive(fd.socket()) {
                    Err(error) if error.kind() == ErrorKind::WouldBlock => return Poll::Pending,
                    found => found,
                },
            }
        };
        let (source, data) = match found {
            Ok(packet) => packet,
            Err(error) => {
                if error.kind() != ErrorKind::Interrupted {
                    delivery.send(self, UdpEvent::Error(error.into()));
                }
                return Poll::Ready(true);
            }
        };
        let (goes_on, is_spent) = lock(&self.0.options).count_message();
        if !goes_on {
            delivery.stop();
        }
        delivery.send(self, UdpEvent::Data(source, data));
        if is_spent {
            delivery.send(self, UdpEvent::Passive);
        }
        Poll::Ready(goes_on)
    }
}
