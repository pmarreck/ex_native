#[derive(Clone, Copy)]
enum SplitTrim {
    False,
    True,
    Other(bool),
}

#[derive(Default)]
struct SplitKeywordOptions {
    parts: Option<Result<Option<usize>, ()>>,
    trim: Option<SplitTrim>,
}

impl SplitKeywordOptions {
    fn parts(&self) -> Result<Option<usize>, ()> {
        self.parts.unwrap_or(Ok(None))
    }

    fn trims_empty_parts(&self) -> bool {
        matches!(self.trim, Some(SplitTrim::True))
    }

    fn trim_is_truthy(&self) -> bool {
        matches!(self.trim, Some(SplitTrim::True | SplitTrim::Other(true)))
    }

    fn starts_with_empty_part(&self) -> bool {
        self.trim.is_none() || matches!(self.trim, Some(SplitTrim::False))
    }

    fn uses_direct_pattern(&self) -> bool {
        let untrimmed = self.starts_with_empty_part();
        match self.parts.unwrap_or(Ok(None)) {
            Ok(None) => untrimmed || self.trims_empty_parts(),
            Ok(Some(2)) => untrimmed,
            _ => false,
        }
    }
}
