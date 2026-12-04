fn intern_atom_words(source: &[u8]) -> Result<List<&'static str>, RuntimeError> {
    let mut atoms = Vec::new();
    for word in word_ranges(source) {
        atoms.push(parse_binary_atom(Some(&source[word]), Some("utf8"), false)?);
    }
    Ok(List::from_values(atoms.into_iter()))
}
