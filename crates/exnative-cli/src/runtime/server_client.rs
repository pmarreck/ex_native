// Monitor reasons retain the original term and stack. Logger describes
// the underlying exception, or a stop when the reason has no exception.
impl crate::RuntimeError {
    pub(crate) fn server_banner(&self) -> String {
        let mut text = match self.source_error() {
            Self::Exited(reason) => format!("** (stop) {}", reason.exit_text()),
            Self::Erlang(reason) => format!("** (stop) {reason}"),
            Self::TypedErlang(reason) => format!("** (stop) {}", reason.exit_text()),
            Self::ErlangAtom { reason, function } => match Self::normalize_atom(reason, function) {
                Some(error) => error.to_string(),
                None => format!("** (stop) {}", crate::exit_atom_text(reason)),
            },
            error => error.to_string(),
        };
        // exit/1 carries the failing callback stack. Returning {:stop, ...}
        // has no exception and never reaches this path.
        if let Self::Source(failure) = self {
            if let Some(builtin) = &failure.builtin
                && let Some(args) = builtin.arguments.frame_arguments()
            {
                let module = crate::inspect_atom(builtin.module);
                text.push_str(&format!("\n    {module}.{}{args}", builtin.function));
            }
            self.server_arithmetic_frame(&mut text);
            let arguments = match &failure.cause {
                Self::TypedFunctionClause { arguments, .. } => arguments.frame_arguments(),
                _ => failure.origin_arguments.as_deref().and_then(|args| args.frame_arguments()),
            };
            text.push('\n');
            text.push_str(&crate::format_source_frame(&failure.origin, arguments, crate::server_frame_label(&failure.origin)));
            for frame in &failure.callers {
                text.push('\n');
                text.push_str(&crate::format_source_frame(frame, None, crate::server_frame_label(frame)));
            }
        }
        text
    }
}

pub fn report<M, R: ExitReason, D>(
    actor: &Actor<M, R, D>,
    name: Option<String>,
    banner: String,
    message: Option<(String, Option<ActorId>)>,
    state: impl FnOnce() -> Option<String>,
) {
    let name = name.as_deref().unwrap_or("<local PID>");
    let (message, from) = message.unwrap_or_else(|| ("Last message: []".to_owned(), None));
    let details = state().map(|state| {
        let stack = from.map(|pid| client(actor, pid)).unwrap_or_default();
        format!("\nState: {state}{stack}")
    }).unwrap_or_default();
    eprintln!("GenServer {name} terminating\n{banner}\n{message}{details}");
}

// Keep call sites on the suspended future. Tokio reinstalls the scope
// on every poll, including after a worker change, and on cancellation.
// Only the actual synchronous wait publishes a snapshot to the server.
use crate::SourceFrame;

#[derive(Clone, Copy)]
pub enum CallApi {
    Elixir,
    Erlang2,
    Erlang3,
}

// Two OTP frames precede the call site and its non-tail parents.
const CLIENT_DEPTH: usize = crate::DEFAULT_BACKTRACE_DEPTH - 2;
type Path = [Option<&'static SourceFrame>; CLIENT_DEPTH];

tokio::task_local! {
    pub(crate) static CALL_PATH: (ActorId, Path);
}

fn path(pid: ActorId, source: Option<&'static SourceFrame>) -> Path {
    let mut sources = CALL_PATH.try_with(|(owner, parents)| {
        if pid == *owner { *parents } else { [None; CLIENT_DEPTH] }
    }).unwrap_or([None; CLIENT_DEPTH]);
    if let Some(frame) = source {
        sources.rotate_right(1);
        sources[0] = Some(frame);
    }
    sources
}

// A recursive call already uses a boxed future. Publish its path through
// the concrete Tokio scope directly so checking Send does not depend on
// the very same recursive future being proven Send first.
pub(crate) fn parent<M, R: ExitReason, D: Default>(
    actor: &Actor<M, R, D>, source: &'static SourceFrame,
) -> (ActorId, Path) {
    let pid = actor.pid();
    (pid, path(pid, Some(source)))
}

// Function arguments finish evaluating before this scope is installed.
pub(crate) fn nested<M, R: ExitReason, D: Default, F: Future + Send>(
    actor: &Actor<M, R, D>, source: &'static SourceFrame, call: F,
) -> impl Future<Output = F::Output> + Send {
    CALL_PATH.scope(parent(actor, source), call)
}

#[derive(Clone, Copy)]
pub(super) struct ClientFrame {
    sources: Path,
    api: CallApi,
    infinite: bool,
}

type Waiting = std::sync::Mutex<Option<ClientFrame>>;
pub struct ActiveFrame<'a>(&'a Waiting);

impl Drop for ActiveFrame<'_> {
    fn drop(&mut self) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

pub(crate) fn waiting<'a, M, R: ExitReason, D: Default>(
    actor: &'a Actor<M, R, D>, source: Option<&'static SourceFrame>, api: CallApi, infinite: bool,
) -> ActiveFrame<'a> {
    let slot = &actor.signals.client_frames;
    let sources = path(actor.pid(), source);
    *slot.lock().unwrap() = Some(ClientFrame { sources, api, infinite });
    ActiveFrame(slot)
}

fn client<M, R: ExitReason, D>(actor: &Actor<M, R, D>, from: ActorId) -> String {
    if actor.system.identity != from.runtime {
        return "\nClient on a different runtime".into();
    }
    let signals = {
        let tasks = actor.system.tasks.lock().unwrap();
        tasks.endpoints.get(&from.process).map(|record| record.signals.clone())
    };
    let Some(signals) = signals else {
        return "\nClient <local PID> is dead".into();
    };
    // OTP describes the client's current wait, even when the request
    // that caused this report timed out before a subsequent call.
    let mut result = "\nClient <local PID> is alive".to_string();
    let snapshot = *signals.client_frames.lock().unwrap();
    let Some(ClientFrame { sources, api, infinite }) = snapshot else {
        return result;
    };
    let line = if infinite { 243 } else { 262 };
    result.push_str(&format!("\n\n    (stdlib 7.3.0.3) gen.erl:{line}: :gen.do_call/4\n"));
    result.push_str(match api {
        CallApi::Elixir => "    (elixir 1.20.5) lib/gen_server.ex:1180: GenServer.call/3",
        CallApi::Erlang2 => "    (stdlib 7.3.0.3) gen_server.erl:1217: :gen_server.call/2",
        CallApi::Erlang3 => "    (stdlib 7.3.0.3) gen_server.erl:1297: :gen_server.call/3",
    });
    for src in sources.into_iter().flatten() {
        result.push('\n');
        result.push_str(&crate::format_source_frame(src, None, crate::server_frame_label(src)));
    }
    result
}
