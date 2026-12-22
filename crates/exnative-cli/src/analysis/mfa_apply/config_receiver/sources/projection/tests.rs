use super::*;

#[test]
fn composed_views_match_concrete_lists() {
    // Every sequence of eight tails and reversals on lists of length
    // zero through six, including exhausted and double-reversed lists.
    let mut paths = Paths::default();
    paths.max_list = 6;
    for len in 0..=paths.max_list {
        for ops in 0..256 {
            let mut view = View::default();
            let mut rows: Vec<_> = (0..len).collect();
            for step in 0..8 {
                let operation = if ops & (1 << step) == 0 {
                    rows = rows.into_iter().skip(1).collect();
                    View::skip(1)
                } else {
                    rows.reverse();
                    View {
                        reversed: true,
                        ..View::default()
                    }
                };
                view = view.then(&operation, &paths);
                for i in 0..len {
                    let expected = rows.iter().position(|&row| row == i);
                    let actual = view.position(Ordinal::new(i, len));
                    assert_eq!(
                        actual.map(|row| (row.index, row.len)),
                        expected.map(|index| (index, rows.len())),
                        "len={len}, ops={ops:08b}, step={step}, row={i}"
                    );
                }
            }
        }
    }
}

#[test]
fn signed_cuts_compose_in_logical_order() {
    let mut paths = Paths::default();
    paths.max_list = 5;
    let mut partial = Paths::default();
    partial.max_list = 2;
    let mut operations = vec![View {
        reversed: true,
        ..View::default()
    }];
    for n in [0, 1, 2, 5, usize::MAX] {
        for back in [false, true] {
            operations.push(View::cut(back, Step::Drop(n)));
            operations.push(View::cut(back, Step::Take(n)));
        }
    }
    for len in 0..=paths.max_list {
        for first in &operations {
            for second in &operations {
                for third in &operations {
                    let mut rows: Vec<_> = (0..len).collect();
                    let mut view = View::default();
                    let mut ends = View::default();
                    for op in [first, second, third] {
                        for &(back, cut) in &op.cuts {
                            if back {
                                rows.reverse();
                            }
                            match cut {
                                Step::Drop(n) => {
                                    rows.drain(..n.min(rows.len()));
                                }
                                Step::Take(n) => rows.truncate(n),
                                Step::Sort | Step::Unique => unreachable!(),
                            }
                            if back {
                                rows.reverse();
                            }
                        }
                        if op.reversed {
                            rows.reverse();
                        }
                        view = view.then(op, &paths);
                        ends = ends.then(op, &partial);
                    }
                    // Runtime lists can exceed the largest finite layout.
                    // Any endpoint the analysis still claims must agree
                    // with actual slicing, including reversed, large takes.
                    for pick in [Pick::First, Pick::FromEnd(1), Pick::FromEnd(2)] {
                        if let Some((back, offset)) = pick.endpoint(&ends, &partial)
                            && offset < len
                        {
                            let index = if back { len - 1 - offset } else { offset };
                            let expected = match pick {
                                Pick::First => rows.first(),
                                Pick::FromEnd(n) => rows.iter().rev().nth(n - 1),
                                _ => unreachable!(),
                            };
                            assert_eq!(Some(&index), expected, "len={len}, rows={rows:?}");
                        }
                    }
                    for i in 0..len {
                        let expected = rows.iter().position(|&row| row == i);
                        let actual = view.position(Ordinal::new(i, len));
                        assert_eq!(
                            actual.map(|row| (row.index, row.len)),
                            expected.map(|index| (index, rows.len()))
                        );
                    }
                }
            }
        }
    }
}
