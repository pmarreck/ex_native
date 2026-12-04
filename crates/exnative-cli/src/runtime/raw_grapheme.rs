enum GraphemeTail {
    Binary,
    EndOfList,
    InvalidInList,
}

enum RawGrapheme {
    Empty,
    Invalid,
    BadArgument,
    Cluster {
        width: usize,
        first: u32,
        tail: GraphemeTail,
    },
}

fn binary_grapheme(bytes: &[u8]) -> RawGrapheme {
    let Some((first, mut width)) = first_utf8_codepoint(bytes) else {
        return if bytes.is_empty() {
            RawGrapheme::Empty
        } else {
            RawGrapheme::Invalid
        };
    };
    if first < 0x80 && first != 0xd && bytes.get(width).is_some_and(u8::is_ascii) {
        return RawGrapheme::Cluster {
            width,
            first,
            tail: GraphemeTail::Binary,
        };
    }

    let mut state = ClusterState::start(first, grapheme_class(first));
    // A leading Prepend sequence wraps the following cluster. The malformed
    // remainder's shape depends on the scan of that following cluster.
    let mut core_width = usize::from(!matches!(state, ClusterState::Prefix));
    let tail = loop {
        let rest = &bytes[width..];
        if rest.is_empty() {
            break if matches!(state, ClusterState::Prefix) {
                GraphemeTail::EndOfList
            } else {
                GraphemeTail::Binary
            };
        }
        let Some((point, step)) = first_utf8_codepoint(rest) else {
            break match state {
                ClusterState::Pictograph | ClusterState::PictographJoin => {
                    return RawGrapheme::BadArgument;
                }
                ClusterState::Extending | ClusterState::Hangul(_) if core_width > 1 => {
                    GraphemeTail::InvalidInList
                }
                _ => GraphemeTail::Binary,
            };
        };
        let Some(next) = state.next(point, grapheme_class(point)) else {
            break GraphemeTail::Binary;
        };
        width += step;
        state = next;
        core_width += usize::from(!matches!(state, ClusterState::Prefix));
    };
    RawGrapheme::Cluster { width, first, tail }
}
