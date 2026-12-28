#[repr(u32)]
enum RegexProperty {
    AllOptions = 0,
    Newline = 20,
}

impl RegexProgram {
    fn unicode_option(&self) -> bool {
        self.0.options & 0x0008_0000 != 0
    }

    fn unsupported_utf_step() -> RuntimeError {
        RuntimeError::ExplicitRuntime(
            b"unsupported (*UTF) byte step inside a character after an empty match".to_vec(),
        )
    }

    pub(super) fn scan_subject(
        &self,
        subject: &[u8],
        offset: usize,
        mut visit: impl FnMut(RegexCaptures<'_>) -> Result<(), RuntimeError>,
    ) -> Result<(), RuntimeError> {
        self.scan(subject, offset, |offsets| visit(RegexCaptures(offsets)))
    }
}
