fn compare_big_float(integer: &Integer, float: f64) -> std::cmp::Ordering {
    if let Integer::Small(value) = integer {
        return compare_small_float(*value, float);
    }
    // Below 2^52 the truncated part fits exactly in i64. At and above
    // 2^52 a finite double is an integer encoded by its significand and shift.
    let truncated = if float.abs() < 4_503_599_627_370_496.0 {
        IBig::from(float as i64)
    } else {
        let bits = float.to_bits();
        let shift = ((bits >> 52) & 0x7ff) as usize - (1023 + 52);
        let significand = (bits & ((1u64 << 52) - 1)) | (1u64 << 52);
        let magnitude = IBig::from(significand) << shift;
        if float.is_sign_negative() {
            -magnitude
        } else {
            magnitude
        }
    };
    compare_fraction(integer.as_big().as_ref().cmp(&truncated), float)
}
