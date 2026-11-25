impl RegexProgram {
    pub(super) fn split(
        &self,
        subject: &super::Binary,
        parts: Option<usize>,
        trim: bool,
    ) -> Result<super::List<super::Binary>, RuntimeError> {
        let input = subject.as_bytes();
        let mut result = Vec::new();
        let mut offset = 0;
        if !input.is_empty() {
            self.scan(input, 0, |captures| {
                let (start, end) = (captures[0], captures[1]);
                if start < offset
                    || parts.is_some_and(|limit| result.len() + 1 >= limit)
                    || (trim && offset == input.len())
                {
                    return Ok(());
                }
                if end < start {
                    return Err(RuntimeError::RegexOptions);
                }
                if start > offset || (!trim && (offset == 0 || end > start)) {
                    result.push(subject.byte_slice(offset, start - offset));
                }
                offset = end;
                Ok(())
            })?;
        }
        if !trim || offset < input.len() {
            result.push(if offset == 0 {
                subject.clone()
            } else {
                subject.byte_slice(offset, input.len() - offset)
            });
        }
        Ok(super::List::from_values(result.into_iter()))
    }
}
