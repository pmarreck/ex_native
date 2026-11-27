// System.get_env/1: String.to_charlist/1 of the name, os:getenv/1, then
// List.to_string/1 of the characters.
fn system_getenv(name: &Binary) -> Result<Option<Binary>, RuntimeError> {
    let points = binary_to_charlist(name.clone(), u32::from)?;
    let Some(bytes) = os_environment_value(points.iter().map(|&point| Some(point)))? else {
        return Ok(None);
    };
    let text: String = os_environment_characters(&bytes)
        .into_iter()
        .map(|point| char::from_u32(point).expect("decoded characters are scalar values"))
        .collect();
    Ok(Some(Binary::Owned(text.into_bytes().into())))
}
