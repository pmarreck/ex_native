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
