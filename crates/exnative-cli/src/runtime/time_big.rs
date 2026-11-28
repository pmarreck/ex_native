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
