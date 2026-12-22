// One current source function per actor. A suspended task may resume on a
// different worker. No thread-local state or lock guard crosses an await.
pub type Location = (&'static str, &'static str, usize);

// Count source entries and active frames in the same critical section
// as the current location. These are per-actor counters, not worker data.
#[derive(Default, Clone, Copy)]
struct Activity {
    location: Option<Location>,
    frames: usize,
    entries: usize,
}

pub struct ActiveFunction<'a> {
    slot: &'a Mutex<Activity>,
    previous: Option<Location>,
}

impl Drop for ActiveFunction<'_> {
    fn drop(&mut self) {
        let mut activity = self.slot.lock().unwrap();
        activity.location = self.previous;
        activity.frames -= 1;
    }
}

impl<M, R: ExitReason, D: Default> Actor<M, R, D> {
    pub fn enter_function(&self, location: Location) -> ActiveFunction<'_> {
        let slot = &self.signals.location;
        let mut activity = slot.lock().unwrap();
        let previous = activity.location.replace(location);
        activity.frames += 1;
        activity.entries = activity.entries.saturating_add(1);
        ActiveFunction { slot, previous }
    }

    pub fn initial_call(&self, pid: ActorId) -> Option<Location> {
        self.read_process(pid, |_, process| process.signals.initial_call())
    }

    pub fn current_function(&self, pid: ActorId) -> Option<Location> {
        self.read_process(pid, |_, process| process.signals.current_function())
    }
}

impl<R> ProcessSignals<R> {
    fn initial_call(&self) -> Location {
        self.initial
            .get()
            .copied()
            .unwrap_or(("erlang", "apply", 2))
    }

    fn current_function(&self) -> Location {
        #[cfg(feature = "actor-client-frames")]
        if let Some(frame) = *self.client_frames.lock().unwrap() {
            return frame.location();
        }
        self.location
            .lock()
            .unwrap()
            .location
            .unwrap_or_else(|| self.initial_call())
    }
}
