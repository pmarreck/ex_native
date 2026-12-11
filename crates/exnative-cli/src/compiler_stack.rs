//! The thread with a large stack that analyzes and emits a program.

/// The stack of the thread that analyzes and emits a program. Analysis
/// recurses over the program's expressions, and a debug build's frames are
/// several times larger than a release build's, so the 8 MB main thread of
/// a debug compiler overflowed on Elixir's 89-case Keyword test fixture. The
/// size is reserved address space; only the pages a program needs are used.
pub(crate) const COMPILER_STACK: usize = 512 * 1024 * 1024;

/// Runs `work` on a thread with `COMPILER_STACK`, or on the current thread
/// where threads cannot be created, such as WASI. A panic in `work` resumes
/// on the calling thread, as if `work` had run there.
pub(crate) fn with_compiler_stack<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    let mut work = Some(work);
    let outcome = std::thread::scope(|scope| {
        let spawned = std::thread::Builder::new()
            .name("exnative".into())
            .stack_size(COMPILER_STACK)
            .spawn_scoped(scope, || (work.take().expect("work runs once"))());
        spawned.ok().map(|handle| handle.join())
    });
    match outcome {
        Some(Ok(value)) => value,
        Some(Err(panic)) => std::panic::resume_unwind(panic),
        None => (work.take().expect("work did not run"))(),
    }
}

#[cfg(test)]
mod compiler_stack_tests {
    use super::with_compiler_stack;

    /// Recurses `depth` times with a 1 KB frame kept alive across each call.
    #[inline(never)]
    fn deep(depth: usize) -> usize {
        let frame = [u8::try_from(depth % 256).expect("below 256"); 1024];
        if depth == 0 {
            return 0;
        }
        let below = deep(depth - 1);
        std::hint::black_box(&frame);
        below + 1
    }

    /// About 64 MB of stack: far beyond a test thread's 2 MB and the 8 MB
    /// main thread that a debug compiler overflowed, so it completes only
    /// on the compiler's own stack.
    #[test]
    #[cfg(not(target_os = "wasi"))]
    fn work_runs_on_a_stack_larger_than_the_main_thread() {
        assert_eq!(with_compiler_stack(|| deep(64 * 1024)), 64 * 1024);
    }

    #[test]
    #[cfg(not(target_os = "wasi"))]
    fn a_panic_resumes_on_the_calling_thread() {
        let outcome =
            std::panic::catch_unwind(|| with_compiler_stack(|| panic!("compiler failed")));
        let payload = outcome.expect_err("the panic resumes");
        assert_eq!(payload.downcast_ref::<&str>(), Some(&"compiler failed"));
    }

    /// Where threads cannot be created, the work runs on the calling thread.
    #[test]
    fn work_returns_its_value() {
        assert_eq!(with_compiler_stack(|| deep(16)), 16);
    }
}
