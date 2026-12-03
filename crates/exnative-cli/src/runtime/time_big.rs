// erlang:convert_time_unit/3 of an integer of any size, rounded down.
fn exn_convert_time_integer(time: &Integer, from: i64, to: i64) -> Integer {
    use ibig::ops::DivEuclid;
    match time {
        Integer::Small(time) => Integer::normalize(ibig::IBig::from(exn_convert_time(*time, from, to))),
        Integer::Big(time) => {
            Integer::normalize((&**time * ibig::IBig::from(to)).div_euclid(ibig::IBig::from(from)))
        }
    }
}

fn exn_positive_time_unit(unit: Integer) -> Option<Integer> {
    let positive = match &unit {
        Integer::Small(value) => *value > 0,
        Integer::Big(value) => **value > ibig::IBig::from(0),
    };
    positive.then_some(unit)
}

fn exn_convert_time_units(time: &Integer, from: &Integer, to: &Integer) -> Integer {
    use ibig::ops::DivEuclid;
    match (from, to) {
        (Integer::Small(from), Integer::Small(to)) => exn_convert_time_integer(time, *from, *to),
        _ => Integer::normalize(
            (&*time.as_big() * &*to.as_big()).div_euclid(&*from.as_big()),
        ),
    }
}
