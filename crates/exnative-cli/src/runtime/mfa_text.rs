fn anonymous_mfa_parent(function: &str) -> Option<(&str, &str)> {
    let name = function.strip_prefix('-')?;
    let (parent, suffix) = name.rsplit_once('/').unwrap_or(("", name));
    let mut fields = suffix.split('-');
    let arity = fields.next()?;
    fields.next()?;
    fields.next()?;
    (fields.next() == Some("") && fields.next().is_none()).then_some((parent, arity))
}

fn format_mfa_text(module: &str, function: &str, suffix: &[u8]) -> Vec<u8> {
    let mut text = Vec::with_capacity(module.len() + function.len() + suffix.len() + 1);
    let parent = anonymous_mfa_parent(function);
    if parent.is_some() {
        text.extend_from_slice(b"anonymous fn");
        text.extend_from_slice(suffix);
        text.extend_from_slice(b" in ");
    }
    text.extend_from_slice(inspect_atom(module).as_bytes());
    text.push(b'.');
    match parent {
        Some((name, arity)) => {
            text.extend_from_slice(atom_function_name(name).as_bytes());
            text.push(b'/');
            text.extend_from_slice(arity.as_bytes());
        }
        None => {
            text.extend_from_slice(atom_function_name(function).as_bytes());
            text.extend_from_slice(suffix);
        }
    }
    text
}
