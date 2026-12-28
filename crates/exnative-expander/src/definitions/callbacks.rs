//! A before-compile macro runs after the module body, with a snapshot
//! of the definitions that will be available to its generated code.
//! An `@on_definition` callback runs after each definition is stored.
use crate::meta::{atom, list, triple};
use crate::{Expanded, attributes, macros, state::Env, unsupported};
use exnative_eval::Value;
use exnative_syntax::term::Term;
use std::rc::Rc;

pub(super) struct Callback {
    receiver: String,
    name: String,
}

impl Callback {
    pub(super) fn run_on_definition(
        kind: &str,
        head: &Term,
        body: Option<&Term>,
        e: &Env,
    ) -> Expanded<()> {
        let Some(module) = e.module.as_deref() else {
            return Ok(());
        };
        let hooks: Vec<Term> = e
            .attributes
            .borrow()
            .accumulated_values("on_definition")
            .to_vec();
        if hooks.is_empty() {
            return Ok(());
        }
        let (call_head, guards) = unpack_guards(head);
        let Some((Term::Atom(name), head_meta, raw_args)) = triple(call_head) else {
            return Ok(());
        };
        let args_terms = list(raw_args).unwrap_or_default();
        let args_val = Value::list(
            args_terms
                .iter()
                .map(Value::from_term)
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| {
                    crate::Stop::Unsupported("@on_definition unrepresentable args".into())
                })?,
        );
        let guards_val = Value::list(
            guards
                .into_iter()
                .map(Value::from_term)
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| {
                    crate::Stop::Unsupported("@on_definition unrepresentable guards".into())
                })?,
        );
        let body_val = match body {
            Some(term) => Value::from_term(term).ok_or_else(|| {
                crate::Stop::Unsupported("@on_definition unrepresentable body".into())
            })?,
            None => Value::nil(),
        };
        let env_val = macros::caller(head_meta, e, None)?;
        let program = e
            .library
            .program()
            .with_lazy_modules(Rc::clone(&e.compiled))
            .with_deterministic_map_order(!matches!(
                e.library.host,
                crate::library::HostModules::Elixir(_)
            ))
            .with_host(attributes::host(module, e));
        for hook in hooks.iter().rev() {
            let (receiver, fun) = match hook {
                Term::Atom(m) => (m.as_str(), "__on_definition__"),
                Term::Tuple(pair) if let [Term::Atom(m), Term::Atom(f)] = pair.as_slice() => {
                    (m.as_str(), f.as_str())
                }
                _ => return unsupported("a malformed @on_definition callback"),
            };
            if !e.compiled.contains_key(receiver) {
                return unsupported(format!("an unavailable @on_definition module {receiver}"));
            }
            e.tracker
                .borrow_mut()
                .remote_dispatch(receiver, crate::lexical::Mode::Compile);
            let call_args = vec![
                env_val.clone(),
                Value::atom(kind),
                Value::atom(name),
                args_val.clone(),
                guards_val.clone(),
                body_val.clone(),
            ];
            if let Err(stop) = program.call(receiver, fun, call_args, false) {
                return unsupported(format!(
                    "@on_definition {receiver}.{fun}/6 stopped: {stop:?}"
                ));
            }
        }
        Ok(())
    }

    pub(super) fn from_term(term: &Term) -> Expanded<Self> {
        let (receiver, name) = match term {
            Term::Atom(receiver) => (receiver.clone(), "__before_compile__".to_owned()),
            Term::Tuple(pair) => {
                let [Term::Atom(receiver), Term::Atom(name)] = pair.as_slice() else {
                    return unsupported("a malformed @before_compile callback");
                };
                (receiver.clone(), name.clone())
            }
            _ => return unsupported("@before_compile without a module"),
        };
        Ok(Self { receiver, name })
    }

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
        let Some(env) = macros::caller(at, e, None)?.to_term() else {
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

fn unpack_guards(mut head: &Term) -> (&Term, Vec<&Term>) {
    let mut guards = Vec::new();
    while let Some((op, _, args)) = triple(head)
        && atom(op) == Some("when")
        && let Some([left, right]) = list(args)
    {
        guards.push(right);
        head = left;
    }
    guards.reverse();
    (head, guards)
}
