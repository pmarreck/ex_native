// The text of a float in an error message, as `inspect/1` writes it. Other
// float text links a C library, which a program should not need for a failure.
fn float_message(value: f64) -> String {
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let magnitude = value.abs();
    let whole = magnitude.fract() == 0.0;
    if magnitude == 0.0 || (whole && (1.0..1.0e16).contains(&magnitude)) {
        return format!("{sign}{magnitude:.1}");
    }
    // Rust's shortest display and Elixir can choose different last digits
    // at a tie. Use the shortest length and format at that precision so
    // the final digit rounds to even. Keep at least one fractional digit.
    let shortest = format!("{magnitude:e}");
    let scientific = match shortest.find('e') {
        Some(1) => shortest.replacen('e', ".0e", 1),
        Some(end) => format!("{magnitude:.0$e}", end - 2),
        None => return format!("{sign}{shortest}"),
    };
    if magnitude >= 9_007_199_254_740_992.0 {
        return format!("{sign}{scientific}");
    }
    let fixed = magnitude.to_string();
    if scientific.len() < fixed.len() {
        format!("{sign}{scientific}")
    } else if let Some((_, fraction)) = fixed.split_once('.') {
        format!("{sign}{magnitude:.0$}", fraction.len())
    } else {
        format!("{sign}{fixed}")
    }
}
