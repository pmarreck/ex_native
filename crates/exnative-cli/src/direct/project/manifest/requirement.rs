//! Check Mix's Elixir requirement with the same Version source used by
//! native applications. The input program cannot replace that module.
use super::{Diagnostic, Manifest, Profile};
use crate::direct::warning;
use exnative_eval::{Evaluated, Host, Value};
use std::{cell::RefCell, rc::Rc};

/// Version reports deprecated operators on stderr. Capture those messages
/// for normal diagnostics without granting project callbacks access to IO.
#[derive(Debug, Default)]
struct Notices(RefCell<Vec<String>>);

impl Host for Notices {
    fn call(&self, module: &str, function: &str, args: &[Value]) -> Option<Evaluated<Value>> {
        let ("Elixir.IO", "puts", [Value::Atom(device), Value::Binary(bytes)]) =
            (module, function, args)
        else {
            return None;
        };
        if device != "stderr" {
            return None;
        }
        let text = std::str::from_utf8(bytes).ok()?.strip_prefix("warning: ")?;
        self.0.borrow_mut().push(text.to_owned());
        Some(Ok(Value::atom("ok")))
    }
}

pub(super) fn check(
    file: &str,
    manifest: &Manifest,
    profile: &Profile,
    root: bool,
    warnings: &mut Vec<Diagnostic>,
) -> Result<(), String> {
    let Some(requirement) = &manifest.elixir else {
        return Ok(());
    };
    let notices = Rc::new(Notices::default());
    let program = profile.library.program().with_host(notices.clone());
    let call = |function: &str, args| {
        program
            .call("Elixir.Version", function, args, false)
            .map_err(|err| format!("{file}: evaluating Version.{function}: {err:?}"))
    };
    let parsed = call(
        "parse_requirement",
        vec![Value::Binary(requirement.as_bytes().to_vec())],
    )?;
    for message in notices.0.take() {
        warnings.push(warning(file, 1, None, message));
    }
    let Value::Tuple(mut pair) = parsed else {
        return Err(format!(
            "{file}: invalid Elixir version requirement {requirement:?}"
        ));
    };
    if !matches!(pair.as_slice(), [Value::Atom(tag), _] if tag == "ok") {
        return Err(format!(
            "{file}: unexpected Version.parse_requirement/1 result"
        ));
    }
    let version = crate::ELIXIR_VERSION;
    let result = call(
        "match?",
        vec![
            Value::Binary(version.as_bytes().to_vec()),
            pair.pop().expect("checked pair"),
        ],
    )?;
    match result.as_boolean() {
        Some(true) => Ok(()),
        Some(false) => {
            let message = format!(
                ":{} requires Elixir {requirement}, compiler targets {version}",
                manifest.app
            );
            if root {
                return Err(format!("{file}: {message}"));
            }
            warnings.push(warning(file, 1, None, message));
            Ok(())
        }
        None => Err(format!("{file}: Version.match?/2 did not return a boolean")),
    }
}
