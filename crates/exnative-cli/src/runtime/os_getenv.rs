// os:getenv/1: the value as a charlist, or None for false.
fn os_getenv<T>(
    name: impl Iterator<Item = Option<u32>>,
    codepoint: impl Fn(u32) -> T,
) -> Result<Option<List<T>>, RuntimeError> {
    Ok(os_environment_value(name)?.map(|bytes| {
        let points: Vec<T> = os_environment_characters(&bytes)
            .into_iter()
            .map(codepoint)
            .collect();
        List::from_values(points.into_iter())
    }))
}
