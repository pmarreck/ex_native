use crate::ExnShared;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ffi::{c_int, c_void};
use std::ops::Range;
use std::ptr::{NonNull, null_mut};

pub(super) fn regex_offset(offset: i64) -> Result<usize, RuntimeError> {
    // OTP parses the option as a nonnegative C int before calling PCRE2.
    c_int::try_from(offset)
        .ok()
        .and_then(|position| usize::try_from(position).ok())
        .ok_or(RuntimeError::RegexOptions)
}

#[link(name = "pcre2-8", kind = "static")]
unsafe extern "C" {
    fn pcre2_config_8(setting: u32, output: *mut c_void) -> c_int;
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
    fn pcre2_pattern_info_8(pattern: *const c_void, info: u32, output: *mut c_void) -> c_int;
    fn pcre2_get_error_message_8(error: c_int, buffer: *mut u8, length: usize) -> c_int;
}

pub(super) fn regex_version() -> Result<Vec<u8>, RuntimeError> {
    const VERSION: u32 = 11;
    // SAFETY: A null output requests the version buffer length in 8-bit code units.
    let needed = unsafe { pcre2_config_8(VERSION, null_mut()) };
    let capacity = usize::try_from(needed)
        .ok()
        .and_then(|length| length.checked_add(1))
        .ok_or(RuntimeError::RegexOptions)?;
    let mut bytes = vec![0; capacity];
    // SAFETY: The buffer holds the queried number of code units plus a terminator.
    let written = unsafe { pcre2_config_8(VERSION, bytes.as_mut_ptr().cast()) };
    let length = usize::try_from(written)
        .ok()
        .and_then(|length| length.checked_sub(1))
        .filter(|&end| bytes.get(end) == Some(&0))
        .ok_or(RuntimeError::RegexOptions)?;
    bytes.truncate(length);
    Ok(bytes)
}

struct RegexCompileContext(NonNull<c_void>);

impl Drop for RegexCompileContext {
    fn drop(&mut self) {
        // This context owns the allocation from pcre2_compile_context_create_8.
        unsafe { pcre2_compile_context_free_8(self.0.as_ptr()) };
    }
}

struct RegexMatchData(NonNull<c_void>);

impl RegexMatchData {
    fn new(pattern: &RegexProgram) -> Result<Self, RuntimeError> {
        // Match data sized from the live pattern can hold every capture.
        let allocated = unsafe {
            pcre2_match_data_create_from_pattern_8(pattern.0.pointer.as_ptr(), null_mut())
        };
        Ok(Self(
            NonNull::new(allocated).ok_or(RuntimeError::SystemLimit)?,
        ))
    }

    fn offsets(&self, count: usize) -> &[usize] {
        // A successful match initializes two offsets per reported capture.
        let pointer = unsafe { pcre2_get_ovector_pointer_8(self.0.as_ptr()) };
        unsafe { std::slice::from_raw_parts(pointer, 2 * count) }
    }
}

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
    pub(super) fn captures(&self) -> RegexCaptures<'_> {
        RegexCaptures(self.data.offsets(self.count))
    }
}

pub(super) struct RegexCaptures<'a>(&'a [usize]);

impl RegexCaptures<'_> {
    pub(super) fn capture_ranges(
        &self,
    ) -> impl ExactSizeIterator<Item = Option<Range<usize>>> + DoubleEndedIterator + '_ {
        self.0.chunks_exact(2).map(capture_range)
    }
}

fn capture_range(pair: &[usize]) -> Option<Range<usize>> {
    let (start, end) = (pair[0], pair[1]);
    (start != usize::MAX).then_some(start..end)
}

struct RegexCode {
    pointer: NonNull<c_void>,
    source: Cow<'static, [u8]>,
    display: RegexDisplay,
    exported: bool,
    options: u32,
    any_crlf: bool,
}

impl Drop for RegexCode {
    fn drop(&mut self) {
        // The last program referencing this compiled pattern has been dropped.
        unsafe { pcre2_code_free_8(self.pointer.as_ptr()) };
    }
}

#[derive(Clone)]
pub(super) struct RegexProgram(ExnShared<RegexCode>, Option<ExnShared<()>>);

#[derive(Clone, Copy)]
pub(super) enum RegexDisplay {
    Sigil(&'static str),
    CompileOptions(&'static str),
}

impl RegexProgram {
    pub(super) fn compile(
        source: &'static [u8],
        options: u32,
        any_crlf: bool,
        exported: bool,
        display: RegexDisplay,
    ) -> Result<Self, RuntimeError> {
        Self::compile_pattern(source, options, any_crlf, exported, display, || {
            Cow::Borrowed(source)
        })
    }

    pub(super) fn compile_dynamic(
        source: &[u8],
        options: u32,
        any_crlf: bool,
        exported: bool,
        display: RegexDisplay,
    ) -> Result<Self, RuntimeError> {
        Self::compile_pattern(source, options, any_crlf, exported, display, || {
            Cow::Owned(source.to_vec())
        })
    }

    fn compile_pattern(
        source: &[u8],
        options: u32,
        any_crlf: bool,
        exported: bool,
        display: RegexDisplay,
        save_source: impl FnOnce() -> Cow<'static, [u8]>,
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
        let pointer = NonNull::new(pointer).ok_or_else(|| pattern_error(error, offset))?;
        Ok(Self(
            ExnShared::new(RegexCode {
                pointer,
                source: save_source(),
                display,
                exported,
                options,
                any_crlf,
            }),
            None,
        ))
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
        let mut data = RegexMatchData::new(self)?;
        let count = self.match_count(subject, start, 0, &mut data)?;
        Ok(count.map(|count| RegexMatch { data, count }))
    }

    fn match_count(
        &self,
        subject: &[u8],
        start: usize,
        options: u32,
        data: &mut RegexMatchData,
    ) -> Result<Option<usize>, RuntimeError> {
        // The pattern, subject, and match data stay live through the call.
        let result = unsafe {
            pcre2_match_8(
                self.0.pointer.as_ptr(),
                subject.as_ptr(),
                subject.len(),
                start,
                options,
                data.0.as_ptr(),
                null_mut(),
            )
        };
        const FIRST_UTF8_ERROR: c_int = -3;
        const LAST_UTF8_ERROR: c_int = -23;
        const BAD_OFFSET: c_int = -33;
        const BAD_UTF_OFFSET: c_int = -36;
        const MATCH_LIMIT: c_int = -47;
        const RECURSION_LIMIT: c_int = -53;
        let limit = match result {
            MATCH_LIMIT => Some("match_limit"),
            RECURSION_LIMIT => Some("match_limit_recursion"),
            _ => None,
        };
        if let Some(limit) = limit {
            return Err(RuntimeError::RegexLimit(self.inspect(), limit));
        }
        if (LAST_UTF8_ERROR..=FIRST_UTF8_ERROR).contains(&result)
            || matches!(result, BAD_OFFSET | BAD_UTF_OFFSET)
        {
            return Err(RuntimeError::InvalidChardata);
        }
        Ok((result > 0).then_some(result as usize))
    }

    fn inspect(&self) -> String {
        match self.0.display {
            RegexDisplay::Sigil(modifiers) => {
                format!(
                    "~r/{}/{modifiers}",
                    super::escape_regex_sigil(&self.0.source)
                )
            }
            RegexDisplay::CompileOptions(options) => {
                format!(
                    "Regex.compile!({}, {options})",
                    super::inspect_binary(&self.0.source)
                )
            }
        }
    }

    pub(super) fn same_pattern(&self, other: &Self) -> bool {
        match (&self.1, &other.1) {
            (Some(left), Some(right)) => ExnShared::ptr_eq(left, right),
            (None, None) => {
                ExnShared::ptr_eq(&self.0, &other.0)
                    || (self.0.exported
                        && other.0.exported
                        && self.0.options == other.0.options
                        && self.0.any_crlf == other.0.any_crlf
                        && self.0.source == other.0.source)
            }
            _ => false,
        }
    }

    pub(super) fn named_ranges(
        &self,
        found: &RegexCaptures<'_>,
        selection: Option<&[&[u8]]>,
    ) -> Result<Vec<Option<Range<usize>>>, RuntimeError> {
        if selection.is_none() && !self.has_duplicate_names_option() {
            return Ok(self
                .capture_name_table()?
                .into_iter()
                .map(|(_, group)| found.capture_ranges().nth(group).flatten())
                .collect());
        }
        let names = self.named_values(found)?;
        Ok(match selection {
            None => names.into_values().collect(),
            Some(selection) => selection
                .iter()
                .map(|name| {
                    // OTP passes the name prefix before the first NUL to PCRE2.
                    let name = &name[..name
                        .iter()
                        .position(|&byte| byte == 0)
                        .unwrap_or(name.len())];
                    names.get(name).cloned().flatten()
                })
                .collect(),
        })
    }

    pub(super) fn named_entries<'a>(
        &'a self,
        found: &'a RegexCaptures<'a>,
    ) -> Result<impl Iterator<Item = (&'a [u8], Option<Range<usize>>)> + 'a, RuntimeError> {
        Ok(self.named_values(found)?.into_iter())
    }

    fn has_duplicate_names_option(&self) -> bool {
        const PCRE2_DUPNAMES: u32 = 0x0000_0040;
        self.0.options & PCRE2_DUPNAMES != 0
    }

    fn named_values(
        &self,
        found: &RegexCaptures<'_>,
    ) -> Result<BTreeMap<&[u8], Option<Range<usize>>>, RuntimeError> {
        use std::collections::btree_map::Entry;
        let mut names = BTreeMap::new();
        let duplicate_names = self.has_duplicate_names_option();
        for (name, group) in self.capture_name_table()? {
            let range = || found.capture_ranges().nth(group).flatten();
            match names.entry(name) {
                Entry::Vacant(entry) => {
                    entry.insert(range());
                }
                Entry::Occupied(mut entry) => {
                    // Explicit :dupnames selects the first participating group.
                    // An inline (?J) alone leaves direct name selection ambiguous.
                    if !duplicate_names {
                        entry.insert(None);
                    } else if entry.get().is_none() {
                        entry.insert(range());
                    }
                }
            }
        }
        Ok(names)
    }

    fn capture_name_table(&self) -> Result<Vec<(&[u8], usize)>, RuntimeError> {
        const NAME_COUNT: u32 = 17;
        const NAME_ENTRY_SIZE: u32 = 18;
        const NAME_TABLE: u32 = 19;
        let pattern = self.0.pointer.as_ptr();
        let mut count = 0u32;
        let mut width = 0u32;
        let mut table = std::ptr::null::<u8>();
        // PCRE2 writes a uint32_t for the first two properties and a pointer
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
            return Err(RuntimeError::RegexCompile(error, 0));
        }
        if count == 0 {
            return Ok(Vec::new());
        }
        let width = width as usize;
        let bytes = (count as usize)
            .checked_mul(width)
            .filter(|&length| length <= isize::MAX as usize)
            .ok_or(RuntimeError::SystemLimit)?;
        if width < 3 || table.is_null() {
            return Err(RuntimeError::RegexOptions);
        }
        // Every entry is width bytes and the resulting names borrow self.
        let table = unsafe { std::slice::from_raw_parts(table, bytes) };
        let mut names = Vec::with_capacity(count as usize);
        for entry in table.chunks_exact(width) {
            let index = usize::from(u16::from_be_bytes([entry[0], entry[1]]));
            let name = &entry[2..];
            let end = name
                .iter()
                .position(|&byte| byte == 0)
                .ok_or(RuntimeError::RegexOptions)?;
            names.push((&name[..end], index));
        }
        Ok(names)
    }

    pub(super) fn is_loaded(&self) -> bool {
        !self.0.exported || self.1.is_some()
    }

    pub(super) fn import_exported(self) -> Self {
        // A new local identity can share the immutable compiled PCRE2 code.
        Self(self.0, Some(ExnShared::new(())))
    }

    pub(super) fn names(
        &self,
    ) -> Result<impl ExactSizeIterator<Item = &[u8]> + DoubleEndedIterator, RuntimeError> {
        let mut entries = self.capture_name_table()?;
        if self.has_duplicate_names_option() {
            entries.dedup_by_key(|(name, _)| *name);
        }
        Ok(entries.into_iter().map(|(name, _)| name))
    }
}

fn pattern_error(error: c_int, offset: usize) -> RuntimeError {
    let mut bytes = [0u8; 256];
    // The library writes the error message into this live byte buffer.
    let length = unsafe { pcre2_get_error_message_8(error, bytes.as_mut_ptr(), bytes.len()) };
    let reason = usize::try_from(length)
        .ok()
        .and_then(|length| bytes.get(..length))
        .and_then(|message| std::str::from_utf8(message).ok());
    match reason {
        Some(text) => RuntimeError::RegexPattern(text.to_owned(), offset),
        None => RuntimeError::RegexCompile(error, offset),
    }
}
