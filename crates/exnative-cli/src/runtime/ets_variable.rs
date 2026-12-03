fn ets_variable(name: &[u8]) -> Option<u32> {
    let digits = name.strip_prefix(b"$")?;
    if digits.is_empty() || (digits.len() > 1 && digits[0] == b'0') {
        return None;
    }
    let mut index = 0u32;
    for &digit in digits {
        if !digit.is_ascii_digit() {
            return None;
        }
        // OTP's match variable indices use a signed 32-bit accumulator.
        index = index.wrapping_mul(10).wrapping_add(u32::from(digit - b'0'));
    }
    (index <= i32::MAX as u32).then_some(index)
}
