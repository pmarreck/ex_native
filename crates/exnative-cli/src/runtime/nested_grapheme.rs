enum NestedGraphemeTail<T> {
    Proper(List<RecursiveItem<T>>),
    Dotted(List<T>, Binary),
    Binary(Binary),
}

struct NestedGraphemeCluster<T> {
    points: Vec<u32>,
    rest: NestedGraphemeTail<T>,
}

type NestedGraphemeFault<T> = ChardataFault<NestedGraphemeTail<T>>;

impl<T: Clone> NestedGraphemeTail<T> {
    fn read(
        &self,
        classify: &impl for<'a> Fn(&'a T) -> NestedPointInput<'a>,
        decode: &impl Fn(&T) -> Option<u32>,
        integer: &impl Fn(u32) -> T,
        binary: &impl Fn(Binary) -> T,
    ) -> ChardataRead<Self> {
        match self {
            Self::Proper(list) => match nested_codepoint(list.clone(), classify, integer, binary) {
                NestedPoint::Proper(flat) => {
                    let Some(RecursiveItem::Leaf(head)) = flat.iter().next() else {
                        return Ok(None);
                    };
                    let point = decode(head).ok_or(NestedGraphemeFault::Integer {
                        continuation: flat.len() > 1,
                    })?;
                    let rest = flat.drop_prefix(1).expect("read chardata head");
                    Ok(Some((point, Self::Proper(rest))))
                }
                NestedPoint::Improper(heads, bytes) => {
                    Self::Dotted(heads, bytes).read(classify, decode, integer, binary)
                }
                NestedPoint::InvalidList(rest) => {
                    Err(NestedGraphemeFault::Encoding(Self::Proper(rest)))
                }
                NestedPoint::InvalidBinary(rest) => {
                    Err(NestedGraphemeFault::Encoding(Self::Binary(rest)))
                }
                NestedPoint::InvalidInteger { continuation } => {
                    Err(NestedGraphemeFault::Integer { continuation })
                }
            },
            Self::Dotted(heads, binary) => {
                let head = heads.iter().next().expect("dotted chardata has a head");
                let point =
                    decode(head).ok_or(NestedGraphemeFault::Integer { continuation: true })?;
                let tail = heads.drop_prefix(1).expect("read chardata head");
                let rest = if tail.len() == 0 {
                    Self::Binary(binary.clone())
                } else {
                    Self::Dotted(tail, binary.clone())
                };
                Ok(Some((point, rest)))
            }
            Self::Binary(value) => {
                let bytes = value.as_bytes();
                if bytes.is_empty() {
                    return Ok(None);
                }
                first_utf8_codepoint(bytes)
                    .map(|(point, width)| {
                        Some((
                            point,
                            Self::Binary(value.byte_slice(width, bytes.len() - width)),
                        ))
                    })
                    .ok_or_else(|| NestedGraphemeFault::Encoding(Self::Binary(value.clone())))
            }
        }
    }

    fn encoding_item(self, binary: &impl Fn(Binary) -> T) -> RecursiveItem<T> {
        match self {
            Self::Proper(rest) => RecursiveItem::Branch(rest),
            Self::Binary(rest) => RecursiveItem::Leaf(binary(rest)),
            Self::Dotted(..) => unreachable!("encoding failures return a binary or a proper list"),
        }
    }
}

fn nested_latin1_tail<T: Clone>(
    tail: &NestedGraphemeTail<T>,
    classify: &impl for<'a> Fn(&'a T) -> NestedPointInput<'a>,
) -> Option<NestedGraphemeTail<T>> {
    let NestedGraphemeTail::Proper(list) = tail else {
        return None;
    };
    let mut cursor = CodepointCursor {
        current: list.clone(),
        pending: List::from_array([]),
    };
    loop {
        match cursor.current.iter().next().cloned() {
            None if cursor.pending.len() == 0 => {
                return Some(NestedGraphemeTail::Proper(cursor.current));
            }
            None => cursor.resume(),
            Some(RecursiveItem::Branch(branch)) => cursor.descend(branch),
            Some(RecursiveItem::Leaf(leaf)) => match classify(&leaf) {
                NestedPointInput::Binary(_) | NestedPointInput::Invalid => return None,
                NestedPointInput::Integer { .. } if cursor.pending.len() == 0 => {
                    return Some(NestedGraphemeTail::Proper(cursor.current));
                }
                NestedPointInput::Integer { .. } => {
                    return match collect_codepoint_prefix(cursor, classify) {
                        NestedPoint::Proper(list) => Some(NestedGraphemeTail::Proper(list)),
                        NestedPoint::Improper(heads, binary) => {
                            Some(NestedGraphemeTail::Dotted(heads, binary))
                        }
                        _ => unreachable!("collecting an exposed integer produces a list"),
                    };
                }
            },
        }
    }
}

fn nested_grapheme<T: Clone>(
    input: List<RecursiveItem<T>>,
    classify: impl for<'a> Fn(&'a T) -> NestedPointInput<'a>,
    decode: impl Fn(&T) -> Option<u32>,
    integer: impl Fn(u32) -> T,
    binary: impl Fn(Binary) -> T,
) -> Result<Option<NestedGraphemeCluster<T>>, NestedGraphemeFault<T>> {
    let mut points = Vec::new();
    let rest = scan_nested_grapheme(
        NestedGraphemeTail::Proper(input),
        &classify,
        &decode,
        &integer,
        &binary,
        |point| points.push(point),
    )?;
    Ok(rest.map(|rest| NestedGraphemeCluster { points, rest }))
}

fn count_nested_graphemes<T: Clone>(
    mut rest: NestedGraphemeTail<T>,
    classify: impl for<'a> Fn(&'a T) -> NestedPointInput<'a>,
    decode: impl Fn(&T) -> Option<u32>,
    integer: impl Fn(u32) -> T,
    binary: impl Fn(Binary) -> T,
) -> Result<usize, NestedGraphemeFault<T>> {
    let mut count = 0;
    loop {
        if let NestedGraphemeTail::Binary(value) = &rest {
            let bytes = value.as_bytes();
            let pairs = bytes
                .windows(2)
                .take_while(|pair| pair[0] != b'\r' && pair[0].is_ascii() && pair[1].is_ascii())
                .count();
            if pairs != 0 {
                count += pairs;
                rest = NestedGraphemeTail::Binary(value.byte_slice(pairs, bytes.len() - pairs));
            }
        }
        let Some(next) = scan_nested_grapheme(rest, &classify, &decode, &integer, &binary, |_| {})?
        else {
            return Ok(count);
        };
        count += 1;
        rest = next;
    }
}

fn scan_nested_grapheme<T: Clone>(
    input: NestedGraphemeTail<T>,
    classify: &impl for<'a> Fn(&'a T) -> NestedPointInput<'a>,
    decode: &impl Fn(&T) -> Option<u32>,
    integer: &impl Fn(u32) -> T,
    binary: &impl Fn(Binary) -> T,
    visit: impl FnMut(u32),
) -> Result<Option<NestedGraphemeTail<T>>, NestedGraphemeFault<T>> {
    let Some((first, mut rest)) = input.read(classify, decode, integer, binary)? else {
        return Ok(None);
    };
    if first < 256
        && first != 13
        && let Some(tail) = nested_latin1_tail(&rest, classify)
    {
        rest = tail;
    }
    scan_grapheme_points(
        first,
        rest,
        |rest| rest.read(classify, decode, integer, binary),
        || NestedGraphemeTail::Proper(List::from_array([])),
        |rest, tail, state, core_width| {
            Ok(match state {
                ClusterState::LineBreak => rest,
                ClusterState::Pictograph | ClusterState::PictographJoin => {
                    let NestedGraphemeTail::Proper(items) = rest else {
                        return Err(NestedGraphemeFault::BadArgument);
                    };
                    let after = List::from_array([tail.encoding_item(binary)]);
                    let prefix: Vec<_> = items.iter().cloned().collect();
                    NestedGraphemeTail::Proper(after.prepend(prefix.into_iter()))
                }
                ClusterState::Extending | ClusterState::Hangul(_) if core_width > 1 => {
                    NestedGraphemeTail::Proper(List::from_array([tail.encoding_item(binary)]))
                }
                _ => tail,
            })
        },
        visit,
    )
    .map(Some)
}

fn scan_grapheme_points<R>(
    first: u32,
    mut rest: R,
    read: impl Fn(&R) -> ChardataRead<R>,
    empty: impl Fn() -> R,
    on_encoding: impl FnOnce(R, R, ClusterState, usize) -> Result<R, ChardataFault<R>>,
    mut visit: impl FnMut(u32),
) -> Result<R, ChardataFault<R>> {
    visit(first);
    let mut state = ClusterState::start(first, grapheme_class(first));
    let mut core_width = usize::from(!matches!(state, ClusterState::Prefix));
    while !matches!(state, ClusterState::Terminal) {
        match read(&rest) {
            Ok(Some((point, next_tail))) => {
                let Some(next_state) = state.next(point, grapheme_class(point)) else {
                    break;
                };
                visit(point);
                rest = next_tail;
                state = next_state;
                core_width += usize::from(!matches!(state, ClusterState::Prefix));
            }
            Ok(None) => {
                if matches!(state, ClusterState::Prefix) {
                    rest = empty();
                }
                break;
            }
            Err(ChardataFault::Encoding(tail)) => {
                return on_encoding(rest, tail, state, core_width);
            }
            Err(other) => return Err(other),
        }
    }
    Ok(rest)
}
