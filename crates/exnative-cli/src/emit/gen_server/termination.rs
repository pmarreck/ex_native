use super::{Mapping, Representation, Type, actor_exit_reason, emit_protected};
use crate::analysis::{FunctionId, GenServerStartPlan, RequestKind};
use std::collections::BTreeMap;
use std::fmt::Write;

pub(super) fn emit<'a>(
    plan: &'a GenServerStartPlan,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    rust.push_str("move |_actor, _reason, _server_arg1, _message, _banner| ");
    representation.begin_actor_callback(rust);
    if let Some(callback) = &plan.terminate {
        rust.push_str("let _server_arg0 = _reason.0.clone(); let (_reason, _banner, _terminate_failed) = match ");
        Callback::Terminate.protect(callback, indices, rust, line, mappings, representation);
        let failure = actor_exit_reason("error", representation);
        write!(rust, " {{ Ok(_) => (_reason, _banner, false), Err(error) if matches!(error.source_error(), RuntimeError::Thrown(_)) => (_reason, _banner, false), Err(error) => ({failure}, Some(error.server_banner()), true) }}; ").unwrap();
    }
    // OTP ignores thrown callback returns. A new failure is reported even
    // if its exit reason would normally suppress a shutdown report.
    let failed = if plan.terminate.is_some() {
        "_terminate_failed || "
    } else {
        ""
    };
    let state = plan.state.expect("initialized server has state");
    let state_text = crate::emit::case::value_text("&_server_arg1", state, representation);
    let name = crate::emit::case::value_text("&name", Type::ATOM, representation);
    write!(
        rust,
        "if {failed}!actor_runtime::ShutdownReason::is_shutdown(&_reason) {{ "
    )
    .unwrap();
    if let Some(policy) = &plan.report_policy {
        rust.push_str("if let Ok(_report @ (\"debug\" | \"summary\")) = ");
        emit_protected(policy, indices, rust, line, mappings, representation);
        rust.push_str(" { ");
    } else {
        rust.push_str("{ let _report = \"debug\"; ");
    }
    write!(rust, "gen_server::report(_actor, _server_name.map(|name| {name}), _banner.unwrap_or_else(|| format!(\"** (stop) {{}}\", _reason.exit_text())), _message, || (_report == \"debug\").then(|| {state_text})); }} }} _reason }})").unwrap();
}

#[derive(Clone, Copy)]
pub(super) enum Callback {
    System,
    Init,
    Terminate,
    Call,
    Cast,
    Info,
    Continue,
}

impl Callback {
    pub(super) fn request(kind: RequestKind) -> Self {
        match kind {
            RequestKind::Call | RequestKind::AliasCall => Self::Call,
            RequestKind::Cast => Self::Cast,
            RequestKind::Stop
            | RequestKind::GetState
            | RequestKind::ReplaceState
            | RequestKind::ChangeCode
            | RequestKind::Terminate
            | RequestKind::Suspend
            | RequestKind::Resume => Self::System,
        }
    }

    // OTP 28.5.0.8. The actor comparisons verify the three frames on each path.
    fn frames(self) -> Option<[String; 3]> {
        let (handler, dispatch) = match self {
            Self::System => return None,
            Self::Init => (("init_it", 2, 2276), ("init_it", 6, 2236)),
            Self::Terminate => (("try_terminate", 3, 2482), ("terminate", 9, 2733)),
            Self::Call => (("try_handle_call", 4, 2470), ("handle_msg", 3, 2499)),
            Self::Cast => (("try_handle_cast", 3, 2460), ("handle_msg", 3, 2418)),
            Self::Info => (("try_handle_info", 3, 2434), ("handle_msg", 3, 2420)),
            Self::Continue => (("try_handle_continue", 3, 2424), ("loop", 4, 2291)),
        };
        Some([
            ("gen_server", handler),
            ("gen_server", dispatch),
            ("proc_lib", ("init_p_do_apply", 3, 333)),
        ].map(|(module, (function, arity, line))|
            format!(r#"SourceFrame {{ module: "{module}", function: "{function}", arity: {arity}, file: "{module}.erl", line: {line}, column: 0 }}"#)))
    }

    pub(super) fn protect<'a>(
        self,
        body: &'a crate::analysis::TypedExpr,
        indices: &BTreeMap<&FunctionId, usize>,
        rust: &mut String,
        line: usize,
        mappings: &mut Vec<Mapping<'a>>,
        representation: Representation<'_>,
    ) {
        let frames = representation.actor_failures.and_then(|_| self.frames());
        if representation.server_stack
            && let Some(frames) = &frames
        {
            write!(
                rust,
                "SERVER_CALLERS.scope(&[{}], async {{ ",
                frames.join(", ")
            )
            .unwrap();
        }
        emit_protected(body, indices, rust, line, mappings, representation);
        if let Some(frames) = frames {
            if representation.server_stack {
                rust.push_str(" }).await");
            }
            // Preserve the same caller frames after leaving the task-local
            // scope for a monitor, failing call, or failed initialization.
            rust.push_str(".map_err(|error| error");
            for frame in frames {
                write!(rust, ".with_source_frame({frame})").unwrap();
            }
            rust.push(')');
        }
    }
}
