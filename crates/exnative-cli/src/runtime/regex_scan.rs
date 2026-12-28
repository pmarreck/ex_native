fn advance_match_offset(subject: &[u8], start: usize, utf8: bool, crlf: bool) -> usize {
    let rest = &subject[start..];
    if crlf && rest.starts_with(b"\r\n") {
        return start + 2;
    }
    start
        + match rest.first() {
            Some(0xc2..=0xdf) if utf8 => 2,
            Some(0xe0..=0xef) if utf8 => 3,
            Some(0xf0..=0xf4) if utf8 => 4,
            _ => 1,
        }
}

impl RegexProgram {
    pub(super) fn scan_subject(
        &self,
        subject: &[u8],
        offset: usize,
        mut visit: impl FnMut(RegexCaptures<'_>) -> Result<(), RuntimeError>,
    ) -> Result<(), RuntimeError> {
        self.scan(subject, offset, |offsets| visit(RegexCaptures(offsets)))
    }

    fn scan(
        &self,
        subject: &[u8],
        mut offset: usize,
        mut visit: impl FnMut(&[usize]) -> Result<(), RuntimeError>,
    ) -> Result<(), RuntimeError> {
        const INFO_ALLOPTIONS: u32 = 0;
        const INFO_NEWLINE: u32 = 20;
        const UTF: u32 = 0x0008_0000;
        const NO_UTF_CHECK: u32 = 0x4000_0000;
        const ANCHORED_NOTEMPTY_ATSTART: u32 = 0x8000_0008;
        let utf8 = self.pattern_info(INFO_ALLOPTIONS)? & UTF != 0;
        let crlf = matches!(self.pattern_info(INFO_NEWLINE)?, 3..=5);
        let mut primary = RegexMatchData::new(self)?;
        let mut anchored = None;
        let mut previous = Vec::new();
        let mut report = |captures: &[usize]| -> Result<(), RuntimeError> {
            if previous.as_slice() != captures {
                visit(captures)?;
                previous.clear();
                previous.extend_from_slice(captures);
            }
            Ok(())
        };
        let mut validated_utf8 = false;
        while offset <= subject.len() {
            // The first match validates the subject. Later offsets must still
            // land on a UTF-8 boundary before skipping PCRE2's validation.
            let flags =
                if validated_utf8 && subject.get(offset).is_none_or(|byte| byte & 0xc0 != 0x80) {
                    NO_UTF_CHECK
                } else {
                    0
                };
            let Some(count) = self.match_count::<false>(subject, offset, flags, &mut primary)?
            else {
                break;
            };
            validated_utf8 = utf8;
            let captures = primary.offsets(count);
            let (start, end) = (captures[0], captures[1]);
            report(captures)?;
            if end > start {
                offset = end;
                continue;
            }
            // OTP retries an empty match at the current search offset.
            if anchored.is_none() {
                anchored = Some(RegexMatchData::new(self)?);
            }
            let data = anchored.as_mut().expect("anchored match data");
            if let Some(count) = self.match_count::<false>(
                subject,
                offset,
                ANCHORED_NOTEMPTY_ATSTART | if utf8 { NO_UTF_CHECK } else { 0 },
                data,
            )? {
                let alternate = data.offsets(count);
                report(alternate)?;
                if alternate[1] > alternate[0] {
                    offset = start + (alternate[1] - alternate[0]);
                    continue;
                }
            }
            offset = if offset == start || start == subject.len() {
                advance_match_offset(subject, start, utf8, crlf)
            } else {
                start
            };
        }
        Ok(())
    }

    fn pattern_info(&self, property: u32) -> Result<u32, RuntimeError> {
        let mut value = 0u32;
        // The requested PCRE2 properties write an unsigned 32-bit value.
        let status = unsafe {
            pcre2_pattern_info_8(
                self.0.pointer.as_ptr(),
                property,
                (&mut value as *mut u32).cast(),
            )
        };
        if status != 0 {
            return Err(RuntimeError::RegexOptions);
        }
        Ok(value)
    }
}
