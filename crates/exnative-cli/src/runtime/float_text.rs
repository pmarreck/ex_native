#[link(name = "exnative_float_short", kind = "static")]
unsafe extern "C" {
    fn exnative_float_short(value: f64, output: *mut u8, capacity: usize) -> usize;
}

fn with_float_text<T>(value: f64, render: impl FnOnce(&[u8]) -> T) -> T {
    let mut bytes = [0u8; 25];
    // The wrapper checks the capacity required by OTP's d2s implementation.
    let length = unsafe { exnative_float_short(value, bytes.as_mut_ptr(), bytes.len()) };
    assert!((1..=bytes.len()).contains(&length));
    render(&bytes[..length])
}

fn format_float(value: f64) -> Binary {
    with_float_text(value, |bytes| Binary::Owned(bytes.into()))
}

fn inspect_float(value: f64) -> Binary {
    if (1.0..1.0e16).contains(&value.abs()) && value.trunc() == value {
        Binary::from_buffer(format!("{}.0", value as i64).into_bytes())
    } else {
        format_float(value)
    }
}
