//! A before-compile macro runs after the module body, with a snapshot
//! of the definitions that will be available to its generated code.
use crate::{Expanded, attributes, macros, state::Env, unsupported};
use exnative_eval::Value;
use exnative_syntax::term::Term;

pub(super) struct Callback {
    receiver: String,
    name: String,
}

impl Callback {
    pub(super) fn register(module: &str, e: &Env, value: &Term) -> Expanded<Self> {
        let Ok(value) = attributes::run(module, e, value) else {
            return unsupported("a computed @before_compile callback that could not be evaluated");
        };
        let (receiver, name) = match value {
            Value::Atom(receiver) => (receiver.to_string(), "__before_compile__".to_owned()),
            Value::Tuple(pair) => {
                let [Value::Atom(receiver), Value::Atom(name)] = pair.as_slice() else {
                    return unsupported("a malformed @before_compile callback");
                };
                (receiver.to_string(), name.to_string())
            }
            _ => return unsupported("@before_compile without a module"),
        };
        Ok(Self { receiver, name })
    }

    pub(super) fn expand(self, at: &Term, e: &Env) -> Expanded<Term> {
        let Some(payload) = macros::external_payload(&self.receiver, e) else {
            return unsupported(format!(
                "an unavailable @before_compile module {}",
                self.receiver
            ));
        };
        if !macros::defines_macro(&payload, &self.name, 1) {
            return unsupported("a non-macro @before_compile callback");
        }
        let Some(env) = macros::caller(at, e, None).to_term() else {
            return unsupported("an unrepresentable @before_compile environment");
        };
        e.tracker
            .borrow_mut()
            .remote_dispatch(&self.receiver, crate::lexical::Mode::Compile);
        let expanded = macros::run_quoted(
            at,
            &self.receiver,
            &payload,
            &self.name,
            &[env],
            false,
            e,
            None,
        )?;
        // The library callback returns :ok when there was an explicit
        // initializer. Only its generated fallback warrants a warning.
        if self.receiver == "Elixir.GenServer"
            && self.name == "__before_compile__"
            && !e.compiled.contains_key(&self.receiver)
            && crate::meta::atom(&expanded) != Some("ok")
            && let Some(module) = e.module.as_deref().and_then(crate::quoted::inspect_atom)
        {
            let message = format!(
                "function init/1 required by behaviour GenServer is not implemented (in module {module}).\n\n\
                 We will inject a default implementation for now:\n\n    def init(init_arg) do\n      {{:ok, init_arg}}\n    end\n\n\
                 You can copy the implementation above or define your own that converts the arguments given to GenServer.start_link/3 to the server state."
            );
            e.warnings
                .borrow_mut()
                .macro_warnings
                .push(crate::Diagnostic::at(
                    at,
                    crate::worded("missing_server_init", message),
                ));
        }
        Ok(expanded)
    }
}
