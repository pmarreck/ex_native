fn os_environment_entries() -> impl Iterator<Item = (Vec<u32>, Vec<u32>)> {
    std::env::vars_os().map(|(name, value)| {
        (
            os_environment_characters(&name.into_encoded_bytes()),
            os_environment_characters(&value.into_encoded_bytes()),
        )
    })
}

fn os_environment_pairs<T>(make: impl Fn(u32) -> T) -> List<crate::ExnShared<(List<T>, List<T>)>> {
    let pairs: Vec<_> = os_environment_entries()
        .map(|(name, value)| {
            crate::ExnShared::new((
                List::from_values(name.into_iter().map(&make)),
                List::from_values(value.into_iter().map(&make)),
            ))
        })
        .collect();
    List::from_values(pairs.into_iter())
}

fn os_environment_assignments<T>(make: impl Fn(u32) -> T) -> List<List<T>> {
    let assignments: Vec<_> = os_environment_entries()
        .map(|(mut name, value)| {
            name.push(u32::from('='));
            name.extend(value);
            List::from_values(name.into_iter().map(&make))
        })
        .collect();
    List::from_values(assignments.into_iter())
}
