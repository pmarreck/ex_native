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
}

impl Traffic {
    pub fn send(&mut self, size: usize) {
        self.sent.add(size);
    }

    pub fn set_unsent(&mut self, size: usize) {
        self.unsent = size;
    }

    pub fn receive(&mut self, size: usize) {
        self.received.add(size);
        let difference = size as f64 - self.received.average;
        self.deviation += (difference - self.deviation) / self.received.count as f64;
    }
}
