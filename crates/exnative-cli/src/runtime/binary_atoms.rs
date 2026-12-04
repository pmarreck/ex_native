fn parse_binary_atom(
    bytes: Option<&[u8]>,
    encoding: Option<&str>,
    existing: bool,
) -> Result<&'static str, RuntimeError> {
    use std::borrow::Cow;

    let name = match (bytes, encoding) {
        (Some(bytes), Some("utf8" | "unicode")) => Cow::Borrowed(utf8_atom_name(bytes, existing)?),
        (Some(bytes), Some("latin1")) => {
            if bytes.len() > ATOM_NAME_LIMIT {
                return Err(atom_name_limit(existing));
            }
            Cow::Owned(bytes.iter().copied().map(char::from).collect())
        }
        (None, Some("utf8" | "unicode" | "latin1")) => {
            return Err(RuntimeError::BifArgument(
                "  * 1st argument: not a binary\n",
            ));
        }
        (Some(_), _) => {
            return Err(RuntimeError::BifArgument(
                "  * 2nd argument: not one of the atoms: latin1, utf8, or unicode\n",
            ));
        }
        (None, _) => {
            return Err(RuntimeError::BifArgument(
                "  * 1st argument: not a binary\n  * 2nd argument: not one of the atoms: latin1, utf8, or unicode\n",
            ));
        }
    };
    intern_atom(name, existing)
}

fn utf8_atom_name(bytes: &[u8], existing: bool) -> Result<&str, RuntimeError> {
    if !existing && bytes.len() > ATOM_NAME_LIMIT * 4 {
        return Err(RuntimeError::SystemLimit);
    }
    match std::str::from_utf8(bytes) {
        Ok(name) if name.chars().nth(ATOM_NAME_LIMIT).is_some() => Err(atom_name_limit(existing)),
        Ok(name) => Ok(name),
        Err(error) => {
            // Construction stops at the limit before decoding another scalar.
            // Existing-atom lookup diagnoses malformed UTF-8 at any position.
            if !existing {
                let prefix = std::str::from_utf8(&bytes[..error.valid_up_to()])
                    .expect("UTF-8 validator reported a valid prefix");
                if prefix.chars().nth(ATOM_NAME_LIMIT - 1).is_some() {
                    return Err(RuntimeError::SystemLimit);
                }
            }
            Err(RuntimeError::BifArgument(
                "  * 1st argument: invalid UTF8 encoding\n",
            ))
        }
    }
}
