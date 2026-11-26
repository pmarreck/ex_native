struct FloatDiagnosticOperand(u64);

impl std::fmt::Display for FloatDiagnosticOperand {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let value = f64::from_bits(self.0);
        // Match Inspect.Float's decimal rule as well as OTP's shortest form.
        if (1.0..1.0e16).contains(&value.abs()) && value.trunc() == value {
            write!(formatter, "{}.0", value as i64)
        } else {
            with_float_text(value, |bytes| {
                formatter.write_str(std::str::from_utf8(bytes).expect("float text is ASCII"))
            })
        }
    }
}
