// Included in the macro expander and in emitted programs. Both owners
// provide a live compiled pattern and choose how to handle match statuses.
unsafe extern "C" {
    fn pcre2_match_data_create_from_pattern_8(
        pattern: *const c_void,
        context: *mut c_void,
    ) -> *mut c_void;
    fn pcre2_match_data_free_8(data: *mut c_void);
    fn pcre2_match_8(
        pattern: *const c_void,
        subject: *const u8,
        length: usize,
        start: usize,
        options: u32,
        data: *mut c_void,
        context: *mut c_void,
    ) -> c_int;
    fn pcre2_get_ovector_pointer_8(data: *mut c_void) -> *const usize;
    fn pcre2_pattern_info_8(pattern: *const c_void, info: u32, output: *mut c_void) -> c_int;
}

struct RegexMatchData(NonNull<c_void>);

impl RegexMatchData {
    fn new(pattern: &RegexProgram) -> Result<Self, RuntimeError> {
        // SAFETY: the borrowed pattern stays live, with PCRE2's default allocator.
        let allocated = unsafe {
            pcre2_match_data_create_from_pattern_8(pattern.pattern_pointer(), null_mut())
        };
        Ok(Self(
            NonNull::new(allocated).ok_or_else(regex_allocation_error)?,
        ))
    }

    fn offsets(&self, count: usize) -> &[usize] {
        // SAFETY: this owner holds the match data until the borrow ends.
        let pointer = unsafe { pcre2_get_ovector_pointer_8(self.0.as_ptr()) };
        // SAFETY: PCRE2 returned a positive count for this match, with
        // two aligned, initialized offsets per capture in its own vector.
        unsafe { std::slice::from_raw_parts(pointer, 2 * count) }
    }
}

impl Drop for RegexMatchData {
    fn drop(&mut self) {
        // SAFETY: the match has completed and no capture pointers escape.
        unsafe { pcre2_match_data_free_8(self.0.as_ptr()) };
    }
}

impl RegexProgram {
    fn match_count<const JIT: bool>(
        &self,
        subject: &[u8],
        start: usize,
        options: u32,
        data: &mut RegexMatchData,
    ) -> Result<Option<usize>, RuntimeError> {
        // SAFETY: the pattern, subject, and private match data stay live
        // through each synchronous call. No capture offsets are borrowed.
        // execute_match supplies either null or its live private JIT context.
        // Only scan sets NO_UTF_CHECK, after validating the same subject.
        let execute = |flags, context| unsafe {
            pcre2_match_8(
                self.pattern_pointer(),
                subject.as_ptr(),
                subject.len(),
                start,
                flags,
                data.0.as_ptr(),
                context,
            )
        };
        self.execute_match::<JIT>(options, execute)
    }
    fn capture_name_table(&self) -> Result<Vec<(&[u8], usize)>, RuntimeError> {
        const NAME_COUNT: u32 = 17;
        const NAME_ENTRY_SIZE: u32 = 18;
        const NAME_TABLE: u32 = 19;
        let pattern = self.pattern_pointer();
        let mut count = 0u32;
        let mut width = 0u32;
        let mut table = std::ptr::null::<u8>();
        // SAFETY: PCRE2 writes a uint32_t for the first two properties and a pointer
        // to storage owned by the compiled pattern for the name table.
        let statuses = unsafe {
            [
                pcre2_pattern_info_8(pattern, NAME_COUNT, std::ptr::from_mut(&mut count).cast()),
                pcre2_pattern_info_8(
                    pattern,
                    NAME_ENTRY_SIZE,
                    std::ptr::from_mut(&mut width).cast(),
                ),
                pcre2_pattern_info_8(pattern, NAME_TABLE, std::ptr::from_mut(&mut table).cast()),
            ]
        };
        if let Some(error) = statuses.into_iter().find(|&status| status != 0) {
            return Err(regex_info_error(error));
        }
        if count == 0 {
            return Ok(Vec::new());
        }
        let width = width as usize;
        let bytes = (count as usize)
            .checked_mul(width)
            .filter(|&length| length <= isize::MAX as usize)
            .ok_or_else(regex_allocation_error)?;
        if width < 3 || table.is_null() {
            return Err(regex_metadata_error());
        }
        // SAFETY: each entry has the reported width. The table is non-null,
        // the byte length was checked and the resulting names borrow self.
        let table = unsafe { std::slice::from_raw_parts(table, bytes) };
        let mut names = Vec::with_capacity(count as usize);
        for entry in table.chunks_exact(width) {
            let index = usize::from(u16::from_be_bytes([entry[0], entry[1]]));
            let name = &entry[2..];
            let end = name
                .iter()
                .position(|&byte| byte == 0)
                .ok_or_else(regex_metadata_error)?;
            names.push((&name[..end], index));
        }
        Ok(names)
    }
}
