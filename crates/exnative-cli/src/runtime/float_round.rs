fn round_float(value: Float) -> Integer {
    integer_from_whole_float(f64::from_bits(value.0).round())
}

fn integer_from_whole_float(whole: f64) -> Integer {
    const SMALL_LIMIT: f64 = 9_223_372_036_854_775_808.0;
    if (-SMALL_LIMIT..SMALL_LIMIT).contains(&whole) {
        return Integer::Small(whole as i64);
    }
    let bits = whole.to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as usize - 1023;
    let mantissa = (bits & ((1 << 52) - 1)) | (1 << 52);
    let magnitude = IBig::from(mantissa) << (exponent - 52);
    Integer::normalize(if whole.is_sign_negative() {
        -magnitude
    } else {
        magnitude
    })
}
