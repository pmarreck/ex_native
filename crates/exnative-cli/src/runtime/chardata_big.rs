impl AppendUtf8 for Integer {
    fn append_utf8(&self, bytes: &mut ChardataBytes) -> Result<(), String> {
        match self {
            Integer::Small(value) => value.append_utf8(bytes),
            Integer::Big(value) => {
                bytes.before_codepoint()?;
                Err(format!("invalid code point {value}"))
            }
        }
    }
}
