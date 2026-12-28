// Shared with emitted programs. Return None to reuse unchanged input.
pub(crate) fn escape_regex_bytes(input: &[u8]) -> Option<Vec<u8>> {
    let escapable = |byte| b".^$*+?()[]{}|#-\\\t\n\x0B\x0C\r ".contains(&byte);
    let first = input.iter().position(|&byte| escapable(byte))?;
    let mut escaped = Vec::with_capacity(input.len());
    escaped.extend_from_slice(&input[..first]);
    for &byte in &input[first..] {
        if escapable(byte) {
            escaped.push(b'\\');
        }
        escaped.push(byte);
    }
    Some(escaped)
}
