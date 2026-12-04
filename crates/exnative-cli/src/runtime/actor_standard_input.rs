use std::sync::mpsc;
use tokio::sync::oneshot;

struct InputRequest {
    prompt: Vec<u8>,
    mode: StandardInputRead,
    encoding: StandardInputEncoding,
    reply: oneshot::Sender<Result<Option<Vec<u8>>, StandardInputError>>,
}

static INPUT_WORKER: Mutex<Option<mpsc::Sender<InputRequest>>> = Mutex::new(None);

pub(super) async fn read_actor_input(
    prompt: Vec<u8>,
    mode: StandardInputRead,
    encoding: StandardInputEncoding,
) -> Result<Option<Vec<u8>>, StandardInputError> {
    let (reply, wait) = oneshot::channel();
    submit_input(InputRequest {
        prompt,
        mode,
        encoding,
        reply,
    })?;
    wait.await.map_err(|_| StandardInputError::Terminated)?
}

fn submit_input(request: InputRequest) -> io::Result<()> {
    let mut worker = INPUT_WORKER
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if worker.is_none() {
        let (send, pending) = mpsc::channel::<InputRequest>();
        // A detached reader lets the runtime exit while a terminal read is pending.
        std::thread::Builder::new()
            .name("exnative-stdin".into())
            .spawn(move || {
                for InputRequest {
                    prompt,
                    mode,
                    encoding,
                    reply,
                } in pending
                {
                    let _ = reply.send(read_standard_input(&prompt, mode, encoding));
                }
            })?;
        *worker = Some(send);
    }
    worker
        .as_ref()
        .expect("standard input worker was initialized")
        .send(request)
        .map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))
}
