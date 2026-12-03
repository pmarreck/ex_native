#[derive(Clone, Copy)]
struct Utf8Failure {
    offset: usize,
    incomplete: bool,
}

impl Utf8Failure {
    fn tag(self) -> &'static str {
        if self.incomplete {
            "incomplete"
        } else {
            "error"
        }
    }
}

fn utf8_prefix(bytes: &[u8]) -> Result<&str, Utf8Failure> {
    std::str::from_utf8(bytes).map_err(|error| {
        let offset = error.valid_up_to();
        let rest = &bytes[offset..];
        // The conversion contract distinguishes a missing continuation
        // byte from a complete sequence that encodes an invalid scalar.
        let width = match rest[0] {
            0xc0..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf7 => 4,
            _ => 1,
        };
        let incomplete =
            rest.len() < width && rest[1..].iter().all(|byte| (0x80..=0xbf).contains(byte));
        Utf8Failure { offset, incomplete }
    })
}
