fn integer_float(value: &Integer) -> Result<f64, RuntimeError> {
    let value = match value {
        Integer::Small(value) => return Ok(*value as f64),
        Integer::Big(value) => value,
    };
    let bytes = integer_magnitude(value.as_ref()).to_le_bytes();
    if bytes.len() > 128 {
        return Err(RuntimeError::Arithmetic);
    }
    // OTP rounds at each 64-bit limb. Rounding the whole integer once can
    // produce different bits when lower limbs fall just above a midpoint.
    const LIMB_BASE: f64 = 18_446_744_073_709_551_616.0;
    let mut float = 0.0;
    for chunk in bytes.chunks(8).rev() {
        let mut word = [0; 8];
        word[..chunk.len()].copy_from_slice(chunk);
        float = float * LIMB_BASE + u64::from_le_bytes(word) as f64;
    }
    let signed = if value.as_ref() < &IBig::from(0) { -float } else { float };
    checked_float(signed)
}
