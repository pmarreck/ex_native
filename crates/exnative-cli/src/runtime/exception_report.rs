// A KeyError struct passed to erlang:error/1, as `raise KeyError, ...` does.
// Native programs report it only at top level, where Exception.blame/3 has
// KeyError.blame/2 replace any message field that is not a binary with
// KeyError.message/2's text plus the hint.
#[derive(Debug)]
struct KeyStructError {
    /// The message field, when it is a binary.
    message: Option<Vec<u8>>,
    /// The inspected key.
    key: String,
    /// The key's name, when it is an atom.
    key_atom: Option<&'static str>,
    /// The term's name, when it is an atom, `nil` included.
    term_atom: Option<&'static str>,
    /// The term as Exception.__format_message_with_term__/2 shows it.
    term: String,
    /// The term's keys in Map.keys/1 or Keyword.keys/1 order, when it is a
    /// map whose keys are all atoms or a keyword list.
    #[allow(dead_code, reason = "only programs that report the error suggest similar keys")]
    keys: Option<Box<[&'static str]>>,
    /// Whether the raise carried `error_info: %{module: Exception}`.
    #[allow(dead_code, reason = "only programs that catch, rescue or report this error read it")]
    error_info: bool,
    /// The raised struct, which a rescue binding takes back by its layout.
    #[allow(dead_code, reason = "only programs that rescue the struct take it back")]
    value: Box<dyn std::any::Any /*exn:send*/>,
}

impl KeyStructError {
    fn fmt_banner(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(bytes) = &self.message {
            return match std::str::from_utf8(bytes) {
                Ok(message) => write!(formatter, "** (KeyError) {message}"),
                Err(_) => write!(formatter, "** (KeyError) {}", inspect_binary(bytes)),
            };
        }
        let message = key_error_message(&self.key);
        match (self.term_atom, self.key_atom) {
            (Some("nil"), _) => write!(formatter, "** (KeyError) {message}"),
            (Some(term), Some(key)) => {
                let term = inspect_atom(term);
                write!(
                    formatter,
                    "** (KeyError) {message} in: {term} (if instead you want to invoke {term}.{key}(), make sure to add parentheses after the function name)"
                )
            }
            _ => write!(
                formatter,
                "** (KeyError) {}",
                key_error_message_in(&self.key, &self.term)
            ),
        }
    }
}

// Another exception struct passed to erlang:error/1. The banner calls the
// module's message/1 instance when the error is reported, as
// Exception.message/1 does, so a message/1 that would raise only matters
// for a report. Actor builds can prepare the result of a pure callback
// before the process exits.
struct RaisedException {
    /// The module as inspect shows it.
    module: &'static str,
    message: Box<dyn Fn() -> Result<Vec<u8>, ExceptionMessageFailure> /*exn:send*/>,
    /// The inspected exception, for the text Exception.message/1 reports
    /// when message/1 raises.
    inspected: Box<dyn Fn() -> String /*exn:send*/>,
    /// Whether the raise carried `error_info: %{module: Exception}`.
    #[allow(dead_code, reason = "only programs that catch, rescue or report this error read it")]
    error_info: bool,
    /// The raised struct, which a rescue binding takes back by its layout.
    #[allow(dead_code, reason = "only programs that rescue the struct take it back")]
    value: Box<dyn std::any::Any /*exn:send*/>,
}

#[derive(Clone)]
struct ExceptionMessageFailure {
    class: &'static str,
    message: String,
}

impl From<RuntimeError> for ExceptionMessageFailure {
    fn from(error: RuntimeError) -> Self {
        let class = error.class().unwrap_or("ErlangError");
        let text = error.to_string();
        let message = text
            .strip_prefix(&format!("** ({class}) "))
            .unwrap_or(&text)
            .to_owned();
        Self { class, message }
    }
}

impl ExceptionMessageFailure {
    fn describe(&self, inspected: &str) -> String {
        format!(
            "got {} with message {} while retrieving Exception.message/1 for {}. Stacktrace:\n",
            self.class,
            inspect_binary(self.message.as_bytes()),
            inspected
        )
    }
}

impl std::fmt::Debug for RaisedException {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "RaisedException({})", self.module)
    }
}

impl RaisedException {
    fn fmt_banner(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let module = self.module;
        match (self.message)() {
            Ok(bytes) => match std::str::from_utf8(&bytes) {
                Ok(message) => write!(formatter, "** ({module}) {message}"),
                Err(_) => write!(formatter, "** ({module}) {}", inspect_binary(&bytes)),
            },
            // Exception.message/1 rescues the failure and describes it,
            // ending with the failure's stacktrace, which has no BEAM
            // frames to show in a native program.
            Err(error) => write!(
                formatter,
                "** ({module}) {}",
                error.describe(&(self.inspected)())
            ),
        }
    }
}
