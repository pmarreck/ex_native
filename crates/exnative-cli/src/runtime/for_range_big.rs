enum IntegerRange<Small, Wide> {
    Small(Small),
    Wide(Wide),
}

impl<Small, Wide> Iterator for IntegerRange<Small, Wide>
where
    Small: Iterator<Item = i64>,
    Wide: Iterator<Item = IBig>,
{
    type Item = Integer;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Small(range) => range.next().map(Integer::Small),
            Self::Wide(range) => range.next().map(Integer::normalize),
        }
    }
}

fn integer_range(first: &Integer, last: &Integer, step: &Integer) -> impl Iterator<Item = Integer> {
    if let (Integer::Small(first), Integer::Small(last), Integer::Small(step)) = (first, last, step) {
        return IntegerRange::Small(for_range(*first, *last, *step, 0, |current, step| {
            current.checked_add(*step)
        }));
    }
    IntegerRange::Wide(for_range(
        first.as_big().into_owned(),
        last.as_big().into_owned(),
        step.as_big().into_owned(),
        IBig::from(0),
        |current, step| Some(current + step),
    ))
}
