//! Compile patterns during expansion with the frontend fork. Only an
//! explicit export needs the bytecode of the runtime version.

use std::ffi::{c_int, c_void};
use std::ptr::{NonNull, null_mut};

use exnative_eval::{Evaluated, Value, error, unsupported};

mod matching;
pub(super) use matching::call;

fn compile_options(options: &[Value]) -> Evaluated<(u32, bool, bool)> {
    let mut flags = 0;
    let mut any_crlf = false;
    let mut export = false;
    for option in options {
        // PCRE2 compile options from pcre2.h. Repeated modifiers leave
        // their duplicates in the quoted term but set a single bit here.
        match option {
            Value::Atom(name) => match name.as_str() {
                "caseless" => flags |= 0x0000_0008,
                "dotall" => flags |= 0x0000_0020,
                "extended" => flags |= 0x0000_0080,
                "firstline" => flags |= 0x0000_0100,
                "multiline" => flags |= 0x0000_0400,
                "ucp" => flags |= 0x0002_0000,
                "ungreedy" => flags |= 0x0004_0000,
                "unicode" => flags |= 0x0008_0000,
                "export" => export = true,
                _ => return unsupported(format!("regex option {name}")),
            },
            Value::Tuple(pair)
                if matches!(pair.as_slice(),
                    [Value::Atom(key), Value::Atom(value)] if key == "newline" && value == "anycrlf"
                ) =>
            {
                any_crlf = true
            }
            _ => return unsupported("unknown compound regex option"),
        }
    }
    Ok((flags, any_crlf, export))
}

pub(super) fn validate(pattern: &[u8], options: &[Value]) -> Evaluated<Value> {
    let (flags, any_crlf, export) = compile_options(options)?;
    compile(pattern, flags, any_crlf)?;
    if export {
        return exported(pattern, flags, any_crlf);
    }
    Ok(Value::atom("ok"))
}

#[link(name = "pcre2-8", kind = "static")]
unsafe extern "C" {
    fn pcre2_compile_context_create_8(context: *mut c_void) -> *mut c_void;
    fn pcre2_compile_context_free_8(context: *mut c_void);
    fn pcre2_set_newline_8(context: *mut c_void, newline: u32) -> c_int;
    fn pcre2_compile_8(
        pattern: *const u8,
        length: usize,
        options: u32,
        error: *mut c_int,
        offset: *mut usize,
        context: *mut c_void,
    ) -> *mut c_void;
    fn pcre2_code_free_8(pattern: *mut c_void);
}

struct Compiled(NonNull<c_void>, u32);

impl std::fmt::Debug for Compiled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Compiled")
    }
}

impl Drop for Compiled {
    fn drop(&mut self) {
        // SAFETY: Sole owner of a successful compile, using PCRE2's allocator.
        unsafe { pcre2_code_free_8(self.0.as_ptr()) };
    }
}

fn compile(pattern: &[u8], flags: u32, any_crlf: bool) -> Evaluated<Compiled> {
    const NEWLINE_ANYCRLF: u32 = 5;
    const ERROR_HEAP_FAILED: c_int = 121;
    let mut code = 0;
    let mut offset = 0;
    let mut context = null_mut();
    if any_crlf {
        // SAFETY: A null general context selects PCRE2's allocator.
        context = unsafe { pcre2_compile_context_create_8(null_mut()) };
        if context.is_null() {
            return unsupported("PCRE2 could not allocate a compile context");
        }
        // SAFETY: The newly allocated context is uniquely owned here.
        if unsafe { pcre2_set_newline_8(context, NEWLINE_ANYCRLF) } != 0 {
            // SAFETY: Configuration failed, so release the context now.
            unsafe { pcre2_compile_context_free_8(context) };
            return unsupported("PCRE2 did not accept the ANYCRLF newline setting");
        }
    }
    // SAFETY: The slice is live for exactly the byte count supplied,
    // including any NUL bytes. Both error outputs are writable, and
    // null selects the default context when no newline was requested.
    let compiled = unsafe {
        pcre2_compile_8(
            pattern.as_ptr(),
            pattern.len(),
            flags,
            &mut code,
            &mut offset,
            context,
        )
    };
    if !context.is_null() {
        // SAFETY: Compilation has returned and retains no context pointer.
        unsafe { pcre2_compile_context_free_8(context) };
    }
    let Some(compiled) = NonNull::new(compiled) else {
        if code == ERROR_HEAP_FAILED {
            return unsupported("PCRE2 ran out of memory compiling a literal regex");
        }
        return error(Value::atom("Elixir.Regex.CompileError"));
    };
    Ok(Compiled(compiled, flags))
}

#[link(name = "exnative-regex-export", kind = "static")]
unsafe extern "C" {
    fn exnative_regex_export(
        source: *const u8,
        length: usize,
        flags: u32,
        any_crlf: c_int,
        size: *mut usize,
    ) -> *mut u8;
    fn exnative_regex_export_free(bytes: *mut u8);
}

/// OTP's exported pattern carries a big-endian CRC32 of the exact
/// serialized program. The bytecode format depends on PCRE2's version.
fn exported(pattern: &[u8], flags: u32, any_crlf: bool) -> Evaluated<Value> {
    let mut size = 0;
    // SAFETY: The input is readable for the stated length, including
    // embedded NULs. The wrapper writes the size before returning bytes.
    let bytes = unsafe {
        exnative_regex_export(
            pattern.as_ptr(),
            pattern.len(),
            flags,
            any_crlf.into(),
            &mut size,
        )
    };
    if bytes.is_null() {
        return unsupported("the runtime PCRE2 cannot export this validated pattern");
    }
    // SAFETY: The serializer returns a single initialized allocation
    // of size bytes. Copy it before freeing it through the same library.
    let code = unsafe { std::slice::from_raw_parts(bytes, size) }.to_vec();
    // SAFETY: The pointer is still owned here and no slice escapes.
    unsafe { exnative_regex_export_free(bytes) };
    let mut crc = u32::MAX;
    for &byte in &code {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 == 0 { 0 } else { 0xedb8_8320 };
        }
    }
    let mut version = b"re-PCRE2".to_vec();
    version.extend_from_slice(&(!crc).to_be_bytes());
    // OTP stores whether the caller passed :unicode. A pattern can
    // also enable UTF mode. A leading (*UTF) alone leaves this byte clear.
    version.extend_from_slice(&[1, u8::from(flags & 0x0008_0000 != 0)]);
    Ok(Value::tuple(vec![
        Value::Binary(version),
        Value::Binary(code),
    ]))
}
#[cfg(test)]
mod tests {
    use super::*;
    use exnative_eval::{Class, Stop};

    fn rejected(result: Evaluated<Value>) -> bool {
        matches!(result, Err(Stop::Raised { class: Class::Error, reason: Value::Atom(name), .. })
            if name == "Elixir.Regex.CompileError")
    }

    #[test]
    fn uses_the_entire_slice_and_accepts_backreferences() {
        assert!(validate(b"", &[]).is_ok());
        assert!(validate(b"a\0(b)\\1", &[]).is_ok());
        assert!(rejected(validate(b"a\0(", &[])));
    }

    #[test]
    fn a_carriage_return_ends_a_comment_under_anycrlf() {
        let extended = Value::atom("extended");
        let newline = Value::Tuple(vec![Value::atom("newline"), Value::atom("anycrlf")]);
        assert!(validate(b"#\r(", std::slice::from_ref(&extended)).is_ok());
        assert!(rejected(validate(b"#\r(", &[extended, newline])));
    }

    #[test]
    fn export_validates_first_and_returns_the_runtime_format() {
        let options = [Value::atom("export")];
        assert!(rejected(validate(b"(", &options)));
        let Ok(Value::Tuple(parts)) = validate(b"ex", &options) else {
            panic!("missing export");
        };
        let [Value::Binary(version), Value::Binary(code)] = parts.as_slice() else {
            panic!("malformed export");
        };
        assert_eq!(version, b"re-PCRE2\xb4\x60\x82\x9e\x01\x00");
        assert!(code.starts_with(b"S2RP\x0a\x00\x2f\x00"));
    }
}
