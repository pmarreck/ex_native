use super::{Mapping, Representation, coerce, initializer, type_name, writer_lock};
use crate::analysis::{EnvCell, FunctionId, Program, Type};
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub(super) fn retained_cell<'a>(
    index: usize,
    cell: &'a EnvCell,
    error: &str,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    initializer(
        "default",
        index,
        cell.defaults.as_ref(),
        cell.layout,
        error,
        indices,
        rust,
        mappings,
        representation,
    );
    initializer(
        "configured",
        index,
        cell.persisted.as_ref(),
        cell.layout,
        error,
        indices,
        rust,
        mappings,
        representation,
    );
    let layout = type_name(cell.layout, representation);
    let persisted = format!("EXN_ENV_PERSISTED_{index}");
    let (get, set, store) = if representation.actor_context {
        writeln!(rust, "static {persisted}: std::sync::Mutex<Option<Option<{layout}>>> = std::sync::Mutex::new(None);").unwrap();
        let lock = format!("{persisted}.lock().unwrap_or_else(|poisoned| poisoned.into_inner())");
        (
            format!("{lock}.clone()"),
            format!("*{lock} = Some(value)"),
            "store",
        )
    } else {
        writeln!(rust, "thread_local! {{ static {persisted}: std::cell::RefCell<Option<Option<{layout}>>> = const {{ std::cell::RefCell::new(None) }}; }}").unwrap();
        (
            format!("{persisted}.with(|cell| cell.borrow().clone())"),
            format!("{persisted}.with(|cell| *cell.borrow_mut() = Some(value))"),
            "write",
        )
    };
    writeln!(
        rust,
        "fn exn_env_persist_{index}(value: Option<{layout}>) {{ {set}; }}"
    )
    .unwrap();
    writeln!(
        rust,
        "fn exn_env_restore_{index}() -> Result<(), {error}> {{
        let persistent = match {get} {{
            Some(saved) => saved,
            None => exn_env_configured_{index}()?,
        }};
        let value = match persistent {{
            Some(value) => Some(value),
            None => exn_env_default_{index}()?,
        }};
        if let Some(value) = value {{ exn_env_{store}_{index}(Some(value), false); }}
        Ok(())
    }}"
    )
    .unwrap();
}

pub(super) fn functions(
    program: &Program,
    error: &str,
    rust: &mut String,
    representation: Representation<'_>,
) {
    let store = if representation.actor_context {
        "store"
    } else {
        "write"
    };
    for application in &program.application_lifecycle {
        let index = application.index;
        writeln!(rust, "static EXN_APP_LOADED_{index}: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);").unwrap();
        writeln!(rust, "fn exn_app_loaded_{index}() -> bool {{ EXN_APP_LOADED_{index}.load(std::sync::atomic::Ordering::Acquire) }}").unwrap();
        writeln!(rust, "fn exn_app_load_{index}() -> Result<bool, {error}> {{ if exn_app_loaded_{index}() {{ return Ok(false); }}").unwrap();
        for cell in &application.cells {
            writeln!(rust, "exn_env_restore_{cell}()?;").unwrap();
        }
        writeln!(
            rust,
            "EXN_APP_LOADED_{index}.store(true, std::sync::atomic::Ordering::Release);"
        )
        .unwrap();
        for child in &application.included {
            writeln!(rust, "exn_app_load_{child}()?;").unwrap();
        }
        rust.push_str("Ok(true) }\n");

        writeln!(rust, "fn exn_app_unload_{index}() -> bool {{ if !exn_app_loaded_{index}() {{ return false; }}").unwrap();
        for cell in &application.cells {
            writeln!(rust, "exn_env_{store}_{cell}(None, false);").unwrap();
        }
        writeln!(
            rust,
            "EXN_APP_LOADED_{index}.store(false, std::sync::atomic::Ordering::Release);"
        )
        .unwrap();
        for child in &application.included {
            writeln!(rust, "exn_app_unload_{child}();").unwrap();
        }
        rust.push_str("true }\n");

        writeln!(
            rust,
            "fn exn_app_transition_{index}(load: bool) -> Result<&'static str, {error}> {{"
        )
        .unwrap();
        if representation.actor_context {
            writer_lock(rust);
        }
        writeln!(
            rust,
            "Ok(if load {{
            if exn_app_load_{index}()? {{ \"ok\" }} else {{ \"already_loaded\" }}
        }} else if exn_app_unload_{index}() {{ \"ok\" }} else {{ \"not_loaded\" }})
        }}"
        )
        .unwrap();
    }
    if representation.application_start && !program.application_lifecycle.is_empty() {
        rust.push_str("fn exn_app_prepare(app: &str) -> std::io::Result<()> { match app { ");
        for application in &program.application_lifecycle {
            write!(rust, "{:?} => exn_app_transition_{}(true).map(|_| ()).map_err(|error| std::io::Error::other(error.to_string())), ",
                application.app, application.index).unwrap();
        }
        rust.push_str("_ => Ok(()), } }\n");
    }
}

pub(in crate::emit) fn transition(
    rust: &mut String,
    (app, index, load): (&str, usize, bool),
    result: Type,
    failure: Type,
    representation: Representation<'_>,
) {
    let action = format!("exn_app_transition_{index}({load})");
    let outcome = if !load && representation.application_start {
        let alive = if representation.inside_environment_controller {
            "_env_process_live"
        } else {
            "|root| _actor.is_alive(root)"
        };
        format!(
            "NATIVE_APPLICATIONS.with_stopped({app:?}, {alive}, || {action}).unwrap_or(Ok(\"running\"))?"
        )
    } else {
        format!("{action}?")
    };
    let shapes = representation.shapes;
    let success = coerce("\"ok\"", Type::ATOM, result, shapes);
    let raw_error =
        format!("crate::ExnShared::new((\"error\", crate::ExnShared::new((_reason, {app:?}))))");
    let error = coerce(&raw_error, failure, result, shapes);
    write!(
        rust,
        "match {outcome} {{ \"ok\" => {success}, _reason => {error} }}"
    )
    .unwrap();
}
