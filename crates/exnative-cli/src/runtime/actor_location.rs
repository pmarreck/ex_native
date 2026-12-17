// One current source function per actor. A suspended task may resume on a
// different worker. No thread-local state or lock guard crosses an await.
pub type Location = (&'static str, &'static str, usize);

pub struct ActiveFunction<'a> {
    slot: &'a Mutex<Option<Location>>,
    previous: Option<Location>,
}

impl Drop for ActiveFunction<'_> {
    fn drop(&mut self) {
        *self.slot.lock().unwrap() = self.previous;
    }
}

impl<M, R: ExitReason, D: Default> Actor<M, R, D> {
    pub fn enter_function(&self, location: Location) -> ActiveFunction<'_> {
        let slot = &self.signals.location;
        let previous = slot.lock().unwrap().replace(location);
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
        self.location
            .lock()
            .unwrap()
            .unwrap_or_else(|| self.initial_call())
    }
}
