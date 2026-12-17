// One recording buffer per process. Recording needs only the local lock.
// The task table serializes changing a live target with process termination.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SavedCall {
    Function(&'static str, &'static str, usize),
    Send,
    Receive,
    Timeout,
}

#[derive(Default)]
struct CallHistory {
    limit: usize,
    events: VecDeque<SavedCall>,
}

impl CallHistory {
    fn record(&mut self, event: SavedCall) {
        if self.limit == 0 {
            return;
        }
        if self.events.len() == self.limit {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }

    fn snapshot(&self) -> Option<Vec<SavedCall>> {
        (self.limit != 0).then(|| self.events.iter().copied().collect())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SaveCallsError {
    Missing,
    InvalidLimit,
}

impl<M, R: ExitReason, D: Default> Actor<M, R, D> {
    pub fn set_saved_calls(
        &self,
        pid: ActorId,
        limit: Option<usize>,
    ) -> Result<usize, SaveCallsError> {
        let tasks = self.system.tasks.lock().unwrap();
        let process = tasks
            .endpoints
            .get(&pid.process)
            .filter(|_| pid.runtime == self.system.identity)
            .ok_or(SaveCallsError::Missing)?;
        let limit = limit
            .filter(|&n| n <= 10_000)
            .ok_or(SaveCallsError::InvalidLimit)?;
        let mut history = process.signals.history.lock().unwrap();
        let old = history.limit;
        *history = CallHistory {
            limit,
            ..CallHistory::default()
        };
        Ok(old)
    }

    pub fn record_call(&self, event: SavedCall) {
        self.signals.history.lock().unwrap().record(event);
    }

    pub fn process_last_calls(&self, pid: ActorId) -> Option<Option<Vec<SavedCall>>> {
        let tasks = self.system.tasks.lock().unwrap();
        let process = tasks
            .endpoints
            .get(&pid.process)
            .filter(|_| pid.runtime == self.system.identity)?;
        Some(process.signals.history.lock().unwrap().snapshot())
    }
}
