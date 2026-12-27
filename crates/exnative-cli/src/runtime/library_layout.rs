impl MessageTerm<'_> {
    /// The syntax that only Elixir's own structs print: a sigil, a call such
    /// as `MapSet.new([1])`, `#DateTime<...>` and `#Stream<[...]>`. A line can
    /// break only in the containers of the last two calls' arguments.
    fn library(&mut self, rest: &[u8]) -> bool {
        let end = |close: u8| rest.iter().position(|&byte| byte == close);
        let length = match rest {
            [b'~', b'D' | b'T' | b'N' | b'U', b'[', ..] => end(b']'),
            [b'~', b'r', b'/', source @ ..] => {
                let mut escaped = false;
                source
                    .iter()
                    .position(|&byte| {
                        let close = byte == b'/' && !escaped;
                        escaped = byte == b'\\' && !escaped;
                        close
                    })
                    .map(|close| close + 3)
            }
            [b'(', ..] => {
                self.take(1);
                self.part(b')');
                while self.text.get(self.next) == Some(&b',') {
                    self.take(1);
                    self.part(b')');
                }
                Some(0)
            }
            _ if rest.starts_with(b"#DateTime<") => end(b'>'),
            _ if rest.starts_with(b"#Stream<") => {
                self.take(8);
                self.part(b'>');
                Some(0)
            }
            _ => None,
        };
        if let Some(length) = length {
            self.take(length + 1);
        }
        length.is_some()
    }
}
