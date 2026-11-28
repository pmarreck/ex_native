// erlang:float_to_list/1 and float_to_binary/1: 20 digits after the point
// in scientific notation and a signed exponent of at least two digits, as
// OTP formats them with "%.20e". Rust's exact formatting rounds the float's
// exact binary value to 21 significant digits, as C's printf does.
fn format_float_scientific(value: f64) -> Binary {
    let text = format!("{value:.20e}");
    let (mantissa, exponent) = text.split_once('e').expect("scientific notation");
    let exponent: i32 = exponent.parse().expect("decimal exponent");
    let sign = if exponent < 0 { '-' } else { '+' };
    Binary::from_buffer(format!("{mantissa}e{sign}{:02}", exponent.unsigned_abs()).into_bytes())
}
