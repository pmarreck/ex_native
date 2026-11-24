use std::ffi::{c_int, c_void};
use std::ptr::{NonNull, null_mut};
use std::rc::Rc;

pub(super) fn regex_offset(offset: i64) -> Result<usize, RuntimeError> {
    // OTP parses the option as a nonnegative C int before calling PCRE2.
    c_int::try_from(offset)
        .ok()
        .and_then(|position| usize::try_from(position).ok())
        .ok_or(RuntimeError::RegexOptions)
}

#[link(name = "pcre2-8", kind = "static")]
unsafe extern "C" {
    fn pcre2_compile_8(
        pattern: *const u8,
        length: usize,
        options: u32,
        error: *mut c_int,
        offset: *mut usize,
        context: *mut c_void,
    ) -> *mut c_void;
    fn pcre2_compile_context_create_8(context: *mut c_void) -> *mut c_void;
    fn pcre2_compile_context_free_8(context: *mut c_void);
    fn pcre2_set_newline_8(context: *mut c_void, newline: u32) -> c_int;
    fn pcre2_code_free_8(pattern: *mut c_void);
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
}

struct RegexCompileContext(NonNull<c_void>);

impl Drop for RegexCompileContext {
    fn drop(&mut self) {
        // This context owns the allocation from pcre2_compile_context_create_8.
        unsafe { pcre2_compile_context_free_8(self.0.as_ptr()) };
    }
}

struct RegexMatchData(NonNull<c_void>);

impl Drop for RegexMatchData {
    fn drop(&mut self) {
        // The match call has completed and no capture pointers escape.
        unsafe { pcre2_match_data_free_8(self.0.as_ptr()) };
    }
}

pub(super) struct RegexMatch {
    data: RegexMatchData,
    count: usize,
}

impl RegexMatch {
    pub(super) fn capture_ranges(
        &self,
    ) -> impl ExactSizeIterator<Item = Option<std::ops::Range<usize>>> + DoubleEndedIterator + '_
    {
        // The match data owns two initialized offsets per reported capture.
        // The iterator borrows the data until it finishes reading them.
        let offsets = unsafe {
            let pointer = pcre2_get_ovector_pointer_8(self.data.0.as_ptr());
            std::slice::from_raw_parts(pointer, 2 * self.count)
        };
        offsets.chunks_exact(2).map(|pair| {
            const UNSET: usize = usize::MAX;
            let (start, end) = (pair[0], pair[1]);
            (start != UNSET).then_some(start..end)
        })
    }
}

struct RegexCode {
    pointer: NonNull<c_void>,
    source: &'static [u8],
    options: u32,
    any_crlf: bool,
    exported: bool,
}

impl Drop for RegexCode {
    fn drop(&mut self) {
        // The last program referencing this compiled pattern has been dropped.
        unsafe { pcre2_code_free_8(self.pointer.as_ptr()) };
    }
}

#[derive(Clone)]
pub(super) struct RegexProgram(Rc<RegexCode>);

impl RegexProgram {
    pub(super) fn compile(
        source: &'static [u8],
        options: u32,
        any_crlf: bool,
        exported: bool,
    ) -> Result<Self, RuntimeError> {
        let mut context = None;
        if any_crlf {
            // A null general context asks PCRE2 to use its default allocator.
            let allocated = unsafe { pcre2_compile_context_create_8(null_mut()) };
            let configured =
                RegexCompileContext(NonNull::new(allocated).ok_or(RuntimeError::SystemLimit)?);
            const NEWLINE_ANY_CRLF: u32 = 5;
            // The compile context is valid for the duration of the call.
            let status = unsafe { pcre2_set_newline_8(configured.0.as_ptr(), NEWLINE_ANY_CRLF) };
            if status != 0 {
                return Err(RuntimeError::RegexCompile(status, 0));
            }
            context = Some(configured);
        }
        let mut error = 0;
        let mut offset = 0;
        // PCRE2 reads the pattern through its explicit byte length and writes
        // diagnostics to the two live output pointers. The context is optional.
        let pointer = unsafe {
            pcre2_compile_8(
                source.as_ptr(),
                source.len(),
                options,
                &mut error,
                &mut offset,
                context
                    .as_ref()
                    .map_or(null_mut(), |context| context.0.as_ptr()),
            )
        };
        let pointer = NonNull::new(pointer).ok_or(RuntimeError::RegexCompile(error, offset))?;
        Ok(Self(Rc::new(RegexCode {
            pointer,
            source,
            options,
            any_crlf,
            exported,
        })))
    }

    pub(super) fn is_match(&self, subject: &[u8]) -> Result<&'static str, RuntimeError> {
        Ok(if self.match_subject(subject, 0)?.is_some() {
            "true"
        } else {
            "false"
        })
    }

    pub(super) fn match_subject(
        &self,
        subject: &[u8],
        start: usize,
    ) -> Result<Option<RegexMatch>, RuntimeError> {
        let pattern = self.0.pointer.as_ptr();
        // PCRE2 derives an appropriately sized match allocation from the live pattern.
        let allocated = unsafe { pcre2_match_data_create_from_pattern_8(pattern, null_mut()) };
        let data = RegexMatchData(NonNull::new(allocated).ok_or(RuntimeError::SystemLimit)?);
        // The pattern, subject, and match data stay live through the call.
        let result = unsafe {
            pcre2_match_8(
                pattern,
                subject.as_ptr(),
                subject.len(),
                start,
                0,
                data.0.as_ptr(),
                null_mut(),
            )
        };
        const FIRST_UTF8_ERROR: c_int = -3;
        const LAST_UTF8_ERROR: c_int = -23;
        const BAD_OFFSET: c_int = -33;
        const BAD_UTF_OFFSET: c_int = -36;
        if (LAST_UTF8_ERROR..=FIRST_UTF8_ERROR).contains(&result)
            || matches!(result, BAD_OFFSET | BAD_UTF_OFFSET)
        {
            return Err(RuntimeError::InvalidChardata);
        }
        // Match data sized from the pattern has space for every capture.
        Ok((result > 0).then(|| RegexMatch {
            data,
            count: result as usize,
        }))
    }

    pub(super) fn same_pattern(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
            || (self.0.exported
                && other.0.exported
                && self.0.options == other.0.options
                && self.0.any_crlf == other.0.any_crlf
                && self.0.source == other.0.source)
    }
}
