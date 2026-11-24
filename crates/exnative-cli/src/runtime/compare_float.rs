fn compare_fraction(ordering: std::cmp::Ordering, float: f64) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    if !ordering.is_eq() {
        return ordering;
    }
    let fraction = float.fract();
    if fraction > 0.0 {
        Ordering::Less
    } else if fraction < 0.0 {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

fn compare_small_float(integer: i64, float: f64) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    const UPPER: f64 = 9_223_372_036_854_775_808.0;
    if float >= UPPER {
        return Ordering::Less;
    }
    if float < -UPPER {
        return Ordering::Greater;
    }
    compare_fraction(integer.cmp(&(float as i64)), float)
}
