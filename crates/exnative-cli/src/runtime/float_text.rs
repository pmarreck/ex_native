#[link(name = "exnative_float_short", kind = "static")]
unsafe extern "C" {
    fn exnative_float_short(value: f64, output: *mut u8, capacity: usize) -> usize;
}

fn format_float(value: f64) -> Binary {
    let mut bytes = [0u8; 25];
    // The wrapper checks the capacity required by OTP's d2s implementation.
    let length = unsafe { exnative_float_short(value, bytes.as_mut_ptr(), bytes.len()) };
    assert!((1..=bytes.len()).contains(&length));
    Binary::Owned((&bytes[..length]).into())
}
