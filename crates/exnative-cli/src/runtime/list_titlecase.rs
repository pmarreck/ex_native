fn list_titlecase<T>(
    input: &List<T>,
    decode: impl Fn(&T) -> Option<u32>,
    encode: impl Fn(char) -> T,
) -> Option<List<T>> {
    let Some(first) = input.iter().next() else {
        return Some(input.clone());
    };
    let point = decode(first).filter(|&point| point <= 0x10ffff)?;
    let Some(point) = char::from_u32(point) else {
        return Some(input.clone());
    };
    let mut scalar = [0; 4];
    let Some(mapped) = titlecase_mapping(point, &mut scalar) else {
        return Some(input.clone());
    };
    let prefix = mapped.chars().map(encode).collect::<Vec<_>>();
    let tail = input.drop_prefix(1).expect("observed head");
    Some(tail.prepend(prefix.into_iter()))
}
