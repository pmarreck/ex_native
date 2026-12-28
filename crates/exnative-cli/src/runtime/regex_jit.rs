#[cfg(target_family = "wasm")]
compile_error!("ExNative.Regex requires a host build with PCRE2 JIT");

// SAFETY: these PCRE2-8 signatures use the native size_t and opaque handles.
// Only a null callback is passed. The owning wrapper enforces lifetimes.
unsafe extern "C" {
    fn pcre2_match_context_create_8(general: *mut c_void) -> *mut c_void;
    fn pcre2_match_context_free_8(context: *mut c_void);
    fn pcre2_jit_stack_create_8(start: usize, max: usize, general: *mut c_void) -> *mut c_void;
    fn pcre2_jit_stack_assign_8(
        context: *mut c_void,
        callback: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
        stack: *mut c_void,
    );
    fn pcre2_jit_stack_free_8(stack: *mut c_void);
}

impl RegexProgram {
    pub(super) fn inspect_jit(&self) -> String {
        format!("#ExNative.Regex<{}>", self.inspect())
    }
}

struct JitStack {
    context: NonNull<c_void>,
    stack: NonNull<c_void>,
}

impl JitStack {
    fn new() -> Option<Self> {
        // SAFETY: null selects PCRE2's default allocator. Check both allocations
        // before assignment. A null callback selects the live stack directly.
        // The context never outlives its stack, including on partial failure.
        unsafe {
            let context = NonNull::new(pcre2_match_context_create_8(null_mut()))?;
            let Some(stack) =
                NonNull::new(pcre2_jit_stack_create_8(32 * 1024, 1024 * 1024, null_mut()))
            else {
                pcre2_match_context_free_8(context.as_ptr());
                return None;
            };
            pcre2_jit_stack_assign_8(context.as_ptr(), None, stack.as_ptr());
            Some(Self { context, stack })
        }
    }
}

impl Drop for JitStack {
    fn drop(&mut self) {
        // SAFETY: the thread owns both allocations exclusively. No match is
        // active at destruction. Free the borrowing context first, each once.
        unsafe {
            pcre2_match_context_free_8(self.context.as_ptr());
            pcre2_jit_stack_free_8(self.stack.as_ptr());
        }
    }
}

fn jit_match(options: u32, execute: impl Fn(u32, *mut c_void) -> c_int) -> c_int {
    thread_local! {
        static LOCAL: Option<JitStack> = JitStack::new();
    }
    // Matching is synchronous without callouts. The pointer never escapes
    // this thread. If allocation or TLS access fails use PCRE2's own stack.
    LOCAL
        .try_with(|local| {
            execute(
                options,
                local.as_ref().map_or(null_mut(), |s| s.context.as_ptr()),
            )
        })
        .unwrap_or_else(|_| execute(options, null_mut()))
}
