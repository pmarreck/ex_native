use std::sync::{Mutex, MutexGuard};

// OTP suspends whoever sends more once this many bytes wait for the system,
// until no more than the lower number do.
const BUSY_SIZE: usize = 8 * 1024;
const FREE_SIZE: usize = 4 * 1024;

/// What went one way through a socket, in sends or in packets of its type.
#[derive(Default)]
struct Flow {
    count: u64,
    bytes: u64,
    largest: usize,
    /// The mean size, which rounds as in OTP because it takes the same steps.
    average: f64,
}

impl Flow {
    fn add(&mut self, size: usize) {
        self.count += 1;
        self.bytes += size as u64;
        self.largest = self.largest.max(size);
        self.average += (size as f64 - self.average) / self.count as f64;
    }
}

/// What a socket has sent and received. It outlasts the connection.
#[derive(Default)]
pub struct Traffic {
    sent: Flow,
    received: Flow,
    /// The mean difference of a packet from the average until then.
    deviation: f64,
    /// How many bytes of sends the system has not taken yet.
    unsent: usize,
    /// Whether OTP would suspend another sender.
    is_busy: bool,
}

impl Traffic {
    pub fn send(&mut self, size: usize) {
        self.sent.add(size);
    }

    pub fn receive(&mut self, size: usize) {
        self.received.add(size);
        let difference = size as f64 - self.received.average;
        self.deviation += (difference - self.deviation) / self.received.count as f64;
    }
}

/// The bytes of a send that wait for the system. None do once it ends.
pub struct Unsent<'a> {
    traffic: &'a Mutex<Traffic>,
    size: usize,
}

impl<'a> Unsent<'a> {
    pub fn new(traffic: &'a Mutex<Traffic>) -> Self {
        Self { traffic, size: 0 }
    }

    pub fn set(&mut self, size: usize) {
        if size != self.size {
            let mut traffic = self.lock();
            traffic.unsent = traffic.unsent - self.size + size;
            traffic.is_busy &= traffic.unsent > FREE_SIZE;
            self.size = size;
        }
    }

    /// Counts a send that has to wait for others, and returns whether it did.
    /// OTP does not know yet of those that it suspends.
    pub fn queue(&mut self, size: usize) -> bool {
        let mut traffic = self.lock();
        if traffic.is_busy {
            return false;
        }
        traffic.send(size);
        traffic.unsent += size;
        traffic.is_busy = traffic.unsent >= BUSY_SIZE;
        self.size = size;
        true
    }

    fn lock(&self) -> MutexGuard<'a, Traffic> {
        self.traffic
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }
}

impl Drop for Unsent<'_> {
    fn drop(&mut self) {
        self.set(0);
    }
}
