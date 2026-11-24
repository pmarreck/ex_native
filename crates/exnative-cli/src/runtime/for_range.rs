fn for_range<T: Ord>(
    first: T,
    last: T,
    step: T,
    zero: T,
    add: impl Fn(&T, &T) -> Option<T>,
) -> impl Iterator<Item = T> {
    use std::cmp::Ordering::{Equal, Greater, Less};

    let direction = step.cmp(&zero);
    let mut next = (direction != Equal).then_some(first);
    std::iter::from_fn(move || {
        let current = next.take()?;
        if matches!((direction, current.cmp(&last)), (Greater, Greater) | (Less, Less)) {
            return None;
        }
        next = add(&current, &step);
        Some(current)
    })
}
