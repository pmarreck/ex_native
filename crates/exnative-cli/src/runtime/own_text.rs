/// What the program's own inspector wrote, marked with its length. The other
/// text of a value escapes control characters, so it has no such mark.
fn own_text(text: &[u8]) -> String {
    let text = String::from_utf8_lossy(text);
    format!("\u{1}{}\u{2}{text}", text.len())
}

/// Where the text of an inspector starts and ends, if `rest` starts with one.
fn own_range(rest: &[u8]) -> Option<std::ops::Range<usize>> {
    let digits = rest.strip_prefix(b"\x01")?;
    let length = digits.iter().position(|&byte| byte == 2)?;
    let size: usize = std::str::from_utf8(&digits[..length]).ok()?.parse().ok()?;
    Some(length + 2..length + 2 + size)
}

/// The text of a value on one line, without the marks of `own_text`.
fn plain_text(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(mark) = rest.find('\u{1}') {
        plain.push_str(&rest[..mark]);
        rest = &rest[mark..];
        let own = own_range(rest.as_bytes()).unwrap_or(0..1);
        plain.push_str(&rest[own.clone()]);
        rest = &rest[own.end..];
    }
    plain.push_str(rest);
    plain
}

impl MessageTerm<'_> {
    /// The text of the program's own inspector is one piece.
    fn own(&mut self, rest: &[u8]) {
        let own = own_range(rest).unwrap_or(0..1);
        self.next += own.start;
        self.take(own.len());
    }
}
