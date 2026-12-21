use std::{ffi::c_void, ptr::null_mut};
#[link(name = "pcre2-8", kind = "static")]
unsafe extern "C" {
    fn pcre2_compile_8(
        pattern: *const u8,
        len: usize,
        options: u32,
        code: *mut i32,
        offset: *mut usize,
        ctx: *mut c_void,
    ) -> *mut c_void;
    fn pcre2_match_data_create_from_pattern_8(code: *mut c_void, ctx: *mut c_void) -> *mut c_void;
    fn pcre2_match_8(
        code: *mut c_void,
        text: *const u8,
        len: usize,
        start: usize,
        opts: u32,
        data: *mut c_void,
        ctx: *mut c_void,
    ) -> i32;
    fn pcre2_match_data_free_8(data: *mut c_void);
    fn pcre2_code_free_8(code: *mut c_void);
}
pub fn matches(pattern: &str, text: &str) -> bool {
    let (mut err, mut pos) = (0, 0);
    // The compiler passes UTF-8 source and uses inline PCRE2 modifiers.
    // Both buffers remain borrowed throughout the calls. Free each allocation
    // with the same PCRE2 library before returning.
    unsafe {
        let code = pcre2_compile_8(
            pattern.as_ptr(),
            pattern.len(),
            0,
            &mut err,
            &mut pos,
            null_mut(),
        );
        if code.is_null() {
            super::fail("cannot compile regular expression")
        }
        let data = pcre2_match_data_create_from_pattern_8(code, null_mut());
        if data.is_null() {
            pcre2_code_free_8(code);
            super::fail("cannot allocate regular expression state")
        }
        let status = pcre2_match_8(code, text.as_ptr(), text.len(), 0, 0, data, null_mut());
        pcre2_match_data_free_8(data);
        pcre2_code_free_8(code);
        if status < -1 {
            super::fail("regular expression match failed")
        }
        status >= 0
    }
}
