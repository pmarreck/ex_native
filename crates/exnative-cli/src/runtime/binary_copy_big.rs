fn binary_copy_big_count(count: Integer) -> Result<usize, RuntimeError> {
    match count {
        Integer::Small(count) => binary_copy_count(count),
        Integer::Big(count) => usize::try_from(count.as_ref()).map_err(|_| {
            if count.as_ref() < &IBig::from(0) {
                RuntimeError::ArgumentRange("2nd")
            } else {
                RuntimeError::BinaryCopyCount
            }
        }),
    }
}
