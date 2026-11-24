impl AppendUtf8 for Integer {
    fn append_utf8(&self, bytes: &mut Vec<u8>) -> Result<(), String> {
        match self {
            Integer::Small(value) => value.append_utf8(bytes),
            Integer::Big(value) => Err(invalid_codepoint(bytes, value.as_ref())),
        }
    }
}
