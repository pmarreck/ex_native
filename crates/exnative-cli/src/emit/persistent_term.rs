use std::fmt::Write as _;

pub(super) fn lock(rust: &mut String) {
    rust.push_str(
        "let _persistent_writer = EXN_PERSISTENT_TERM_WRITER.lock().unwrap_or_else(|poisoned| poisoned.into_inner()); ",
    );
}

pub(super) fn cell(index: usize, layout: &str, actor: bool, error: &str, rust: &mut String) {
    if actor {
        writeln!(
            rust,
            "static EXN_PERSISTENT_TERM_{index}: std::sync::Mutex<Option<{layout}>> = std::sync::Mutex::new(None);"
        )
        .unwrap();
        writeln!(
            rust,
            "fn exn_env_read_{index}() -> Result<Option<{layout}>, {error}> {{\n    Ok(EXN_PERSISTENT_TERM_{index}.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone())\n}}"
        )
        .unwrap();
        writeln!(
            rust,
            "fn exn_env_write_{index}(value: Option<{layout}>, _persistent: bool) {{"
        )
        .unwrap();
        lock(rust);
        writeln!(
            rust,
            "*EXN_PERSISTENT_TERM_{index}.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = value;\n}}"
        )
        .unwrap();
        writeln!(
            rust,
            "fn exn_persistent_term_erase_{index}() -> &'static str {{"
        )
        .unwrap();
        lock(rust);
        writeln!(
            rust,
            "if EXN_PERSISTENT_TERM_{index}.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take().is_some() {{ \"true\" }} else {{ \"false\" }}\n}}"
        )
        .unwrap();
    } else {
        writeln!(
            rust,
            "thread_local! {{ static EXN_PERSISTENT_TERM_{index}: std::cell::RefCell<Option<{layout}>> = const {{ std::cell::RefCell::new(None) }}; }}"
        )
        .unwrap();
        writeln!(
            rust,
            "fn exn_env_read_{index}() -> Result<Option<{layout}>, {error}> {{\n    Ok(EXN_PERSISTENT_TERM_{index}.with(|value| value.borrow().clone()))\n}}\nfn exn_env_write_{index}(value: Option<{layout}>, _persistent: bool) {{\n    EXN_PERSISTENT_TERM_{index}.with(|cell| *cell.borrow_mut() = value);\n}}\nfn exn_persistent_term_erase_{index}() -> &'static str {{\n    if EXN_PERSISTENT_TERM_{index}.with(|value| value.borrow_mut().take()).is_some() {{ \"true\" }} else {{ \"false\" }}\n}}",
        )
        .unwrap();
    }
}
