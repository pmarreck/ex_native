fn parse_charlist_atom(chars: Option<Vec<char>>, existing: bool) -> Result<&'static str, RuntimeError> {
    const NAME_LIMIT: usize = 255;
    const ATOM_LIMIT: usize = 1_048_576;
    static TABLE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<&'static str>>> =
        std::sync::OnceLock::new();

    let chars = chars.ok_or_else(|| atom_argument("not a list of characters"))?;
    if chars.len() > NAME_LIMIT {
        return Err(if existing {
            atom_argument("not an already existing atom")
        } else {
            RuntimeError::SystemLimit
        });
    }
    let name: String = chars.into_iter().collect();
    let mut table = TABLE
        .get_or_init(|| std::sync::Mutex::new(STATIC_NATIVE_ATOMS.iter().copied().collect()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(&atom) = table.get(name.as_str()) {
        return Ok(atom);
    }
    if existing {
        return Err(atom_argument("not an already existing atom"));
    }
    if table.len() >= ATOM_LIMIT {
        return Err(RuntimeError::SystemLimit);
    }

    // Interned atom names remain alive through program exit.
    let atom: &'static str = Box::leak(name.into_boxed_str());
    table.insert(atom);
    Ok(atom)
}

fn atom_argument(detail: &str) -> RuntimeError {
    RuntimeError::RaisedArgument(
        format!("errors were found at the given arguments:\n\n  * 1st argument: {detail}\n")
            .into_bytes(),
    )
}
