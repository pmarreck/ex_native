fn regex_escape(value: Binary) -> Binary {
    let input = value.as_bytes();
    let escapable = |byte| b".^$*+?()[]{}|#-\\\t\n\x0B\x0C\r ".contains(&byte);
    let Some(first) = input.iter().position(|&byte| escapable(byte)) else {
        return value;
    };

    let mut escaped = Vec::with_capacity(input.len());
    escaped.extend_from_slice(&input[..first]);
    for &byte in &input[first..] {
        if escapable(byte) {
            escaped.push(b'\\');
        }
        escaped.push(byte);
    }
    Binary::from_buffer(escaped)
}
