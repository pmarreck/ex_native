//! The native operation used by Kernel.sigil_r/2 for plain text. Only
//! compilation matters here. Matching and importing belong to the runtime.

use std::ffi::{c_int, c_void};
use std::ptr::null_mut;

use exnative_eval::{Evaluated, Host, Value, error, unsupported};

#[derive(Debug)]
pub(crate) struct RegexHost;

impl Host for RegexHost {
    fn call(&self, module: &str, function: &str, args: &[Value]) -> Option<Evaluated<Value>> {
        if (module, function) != ("exnative_regex", "validate") {
            return None;
        }
        let [Value::Binary(pattern), Value::List { items, tail: None }] = args else {
            return Some(unsupported(
                "invalid arguments for literal regex validation",
            ));
        };
        Some(validate(pattern, items))
    }
}

fn validate(pattern: &[u8], options: &[Value]) -> Evaluated<Value> {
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
    compile(pattern, flags, any_crlf)?;
    if export {
        // /E exposes the actual bytes to user code. The exchange's
        // source-only representation is valid only inside :re.import.
        return unsupported("the exported PCRE2 bytes of a literal regex with /E");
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

fn compile(pattern: &[u8], flags: u32, any_crlf: bool) -> Evaluated<()> {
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
    if compiled.is_null() {
        if code == ERROR_HEAP_FAILED {
            return unsupported("PCRE2 ran out of memory compiling a literal regex");
        }
        return error(Value::atom("Elixir.Regex.CompileError"));
    }
    // SAFETY: This is the sole owner of the program PCRE2 just allocated.
    unsafe { pcre2_code_free_8(compiled) };
    Ok(())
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
    fn export_does_not_hide_compile_errors_or_invent_bytes() {
        let options = [Value::atom("export")];
        assert!(rejected(validate(b"(", &options)));
        assert!(matches!(
            validate(b"a", &options),
            Err(Stop::Unsupported(_))
        ));
    }
}
