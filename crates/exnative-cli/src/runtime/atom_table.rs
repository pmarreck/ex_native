const ATOM_NAME_LIMIT: usize = 255;

fn parse_charlist_atom(
    chars: Option<Vec<char>>,
    existing: bool,
) -> Result<&'static str, RuntimeError> {
    let chars = chars.ok_or(RuntimeError::BifArgument(
        "  * 1st argument: not a list of characters\n",
    ))?;
    if chars.len() > ATOM_NAME_LIMIT {
        return Err(atom_name_limit(existing));
    }
    intern_atom(
        std::borrow::Cow::Owned(chars.into_iter().collect()),
        existing,
    )
}

fn intern_atom(
    name: std::borrow::Cow<'_, str>,
    existing: bool,
) -> Result<&'static str, RuntimeError> {
    const ATOM_LIMIT: usize = 1_048_576;
    static TABLE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<&'static str>>> =
        std::sync::OnceLock::new();

    let mut table = TABLE
        .get_or_init(|| std::sync::Mutex::new(STATIC_NATIVE_ATOMS.iter().copied().collect()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(&atom) = table.get(name.as_ref()) {
        return Ok(atom);
    }
    if existing {
        return Err(unknown_atom());
    }
    if table.len() >= ATOM_LIMIT {
        return Err(RuntimeError::SystemLimit);
    }

    // Interned atom names remain alive through program exit.
    let atom: &'static str = Box::leak(name.into_owned().into_boxed_str());
    table.insert(atom);
    Ok(atom)
}

fn atom_name_limit(existing: bool) -> RuntimeError {
    if existing {
        unknown_atom()
    } else {
        RuntimeError::SystemLimit
    }
}

fn unknown_atom() -> RuntimeError {
    RuntimeError::BifArgument("  * 1st argument: not an already existing atom\n")
}
