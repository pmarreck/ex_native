fn charlist_grapheme_width<T>(
    input: &List<T>,
    decode: impl Fn(&T) -> Option<u32>,
) -> Result<usize, bool> {
    let mut points = input.iter().peekable();
    let Some(head) = points.next() else {
        return Ok(0);
    };
    let length = input.len();
    let head = decode(head).ok_or(length > 1)?;
    // Consecutive Latin-1 codepoints are separate clusters except CRLF.
    if length == 1
        || (head < 256
            && head != 13
            && points
                .peek()
                .is_some_and(|point| decode(*point).is_some_and(|point| point < 256)))
    {
        return Ok(1);
    }
    let mut state = ClusterState::start(head, grapheme_class(head));
    let mut width = 1;
    for (index, point) in points.enumerate() {
        if matches!(state, ClusterState::Terminal) {
            break;
        }
        let point = decode(point).ok_or(index + 2 < length)?;
        let Some(next) = state.next(point, grapheme_class(point)) else {
            break;
        };
        state = next;
        width += 1;
    }
    Ok(width)
}
