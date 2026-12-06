fn improper_grapheme<T: Clone, E: ChardataEnd<T>>(
    input: ChardataTail<T, E>,
    classify: &impl for<'a> Fn(&'a T) -> NestedPointInput<'a>,
    decode: &impl Fn(&T) -> Option<u32>,
    binary: &impl Fn(Binary) -> T,
    visit: impl FnMut(u32),
) -> Result<Option<ChardataTail<T, E>>, ChardataFault<ChardataTail<T, E>>> {
    let Some((first, mut rest)) = input.read(classify, decode, binary)? else {
        return Ok(None);
    };
    if first < 256
        && first != 13
        && let Some(tail) = rest.latin1_tail(classify, binary)
    {
        rest = tail;
    }
    scan_grapheme_points(
        first,
        rest,
        |rest| rest.read(classify, decode, binary),
        ChardataTail::empty,
        |rest, tail, state, core_width| {
            Ok(match state {
                ClusterState::LineBreak => rest,
                ClusterState::Pictograph | ClusterState::PictographJoin => {
                    let ChardataTail::List(items, None) = rest else {
                        return Err(ChardataFault::BadArgument);
                    };
                    let prefix: Vec<_> = items.iter().cloned().collect();
                    ChardataTail::empty()
                        .prepend(std::iter::once(tail.item(binary)))
                        .prepend(prefix.into_iter())
                }
                ClusterState::Extending | ClusterState::Hangul(_) if core_width > 1 => {
                    ChardataTail::empty().prepend(std::iter::once(tail.item(binary)))
                }
                _ => tail,
            })
        },
        visit,
    )
    .map(Some)
}

fn count_improper_graphemes<T: Clone, E: ChardataEnd<T>>(
    mut rest: ChardataTail<T, E>,
    classify: impl for<'a> Fn(&'a T) -> NestedPointInput<'a>,
    decode: impl Fn(&T) -> Option<u32>,
    binary: impl Fn(Binary) -> T,
) -> Result<usize, ChardataFault<ChardataTail<T, E>>> {
    let mut count = 0;
    while let Some(next) = improper_grapheme(rest, &classify, &decode, &binary, |_| {})? {
        count += 1;
        rest = next;
    }
    Ok(count)
}
