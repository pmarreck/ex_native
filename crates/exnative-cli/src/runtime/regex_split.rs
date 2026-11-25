impl RegexProgram {
    pub(super) fn split<Captures>(
        &self,
        subject: &super::Binary,
        parts: Option<usize>,
        trim: bool,
        include_captures: bool,
        mut select: impl FnMut(RegexCaptures<'_>) -> Result<Captures, RuntimeError>,
    ) -> Result<super::List<super::Binary>, RuntimeError>
    where
        Captures: IntoIterator<Item = Range<usize>>,
    {
        let input = subject.as_bytes();
        let mut result = Vec::new();
        let mut offset = 0;
        let mut sections = 0;
        if !input.is_empty() {
            self.scan_subject(input, 0, |found| {
                for Range { start, end } in select(found)? {
                    if parts.is_some_and(|limit| sections + 1 >= limit)
                        || (trim && offset == input.len())
                    {
                        break;
                    }
                    if start < offset {
                        continue;
                    }
                    if end < start {
                        return Err(RuntimeError::RegexOptions);
                    }
                    let keep = start - offset;
                    let repeated_empty = keep == 0 && offset != 0 && start == end;
                    if repeated_empty {
                        // A captured separator consumes a part even when suppressed.
                        sections += usize::from(include_captures);
                    } else {
                        if keep != 0 || !trim {
                            result.push(subject.byte_slice(offset, keep));
                        }
                        if include_captures {
                            result.push(subject.byte_slice(start, end - start));
                        }
                        sections += usize::from(keep != 0 || !trim || include_captures);
                    }
                    offset = end;
                }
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
