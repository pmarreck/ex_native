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
    fn scan(
        &self,
        subject: &[u8],
        mut offset: usize,
        mut visit: impl FnMut(&[usize]) -> Result<(), RuntimeError>,
    ) -> Result<(), RuntimeError> {
        const NO_UTF_CHECK: u32 = 0x4000_0000;
        const ANCHORED_NOTEMPTY_ATSTART: u32 = 0x8000_0008;
        let utf8 = self.utf8()?;
        let crlf = self.crlf()?;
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
                // (*UTF) enables UTF matching without setting OTP's :unicode
                // option. OTP would step one byte into this character. Never
                // supply a continuation byte to PCRE2 with NO_UTF_CHECK.
                if utf8 && !self.unicode_option() && subject.get(start).is_some_and(|b| *b >= 0xc0)
                {
                    return Err(Self::unsupported_utf_step());
                }
                advance_match_offset(subject, start, utf8, crlf)
            } else {
                start
            };
        }
        Ok(())
    }
}

impl RegexProgram {
    fn utf8(&self) -> Result<bool, RuntimeError> {
        Ok(self.pattern_info(RegexProperty::AllOptions)? & 0x0008_0000 != 0)
    }

    fn crlf(&self) -> Result<bool, RuntimeError> {
        Ok(matches!(self.pattern_info(RegexProperty::Newline)?, 3..=5))
    }

    fn pattern_info(&self, property: RegexProperty) -> Result<u32, RuntimeError> {
        let mut value = 0u32;
        // SAFETY: The pattern is live. Every RegexProperty writes one u32.
        let status = unsafe {
            pcre2_pattern_info_8(
                self.pattern_pointer(),
                property as u32,
                (&mut value as *mut u32).cast(),
            )
        };
        if status != 0 {
            return Err(regex_metadata_error());
        }
        Ok(value)
    }
}
