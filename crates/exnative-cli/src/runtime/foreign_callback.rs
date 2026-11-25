struct ScopedCallback<F> {
    owner: std::thread::ThreadId,
    wrong_thread: std::sync::atomic::AtomicBool,
    running: std::cell::Cell<bool>,
    failure: std::cell::UnsafeCell<Option<RuntimeError>>,
    closure: std::cell::UnsafeCell<F>,
}

impl<F> ScopedCallback<F> {
    fn new(closure: F) -> Self {
        Self {
            owner: std::thread::current().id(),
            wrong_thread: std::sync::atomic::AtomicBool::new(false),
            running: std::cell::Cell::new(false),
            failure: std::cell::UnsafeCell::new(None),
            closure: std::cell::UnsafeCell::new(closure),
        }
    }

    // C must pass back the original live context and finish using it before
    // returning. Other threads may access only the immutable owner and flag.
    unsafe fn invoke<R: Default>(
        context: *mut std::ffi::c_void,
        invoke: impl FnOnce(&mut F) -> Result<R, RuntimeError>,
    ) -> R {
        use std::sync::atomic::Ordering;

        let context = context.cast::<Self>();
        unsafe {
            if (*context).owner != std::thread::current().id() {
                (*context).wrong_thread.store(true, Ordering::Release);
                return R::default();
            }
            if (*context).wrong_thread.load(Ordering::Acquire) {
                return R::default();
            }
            let failure = (*context).failure.get();
            if (*failure).is_some() {
                return R::default();
            }
            if (*context).running.replace(true) {
                *failure = Some(RuntimeError::ForeignCallbackReentered);
                return R::default();
            }
            let result = invoke(&mut *(*context).closure.get());
            (*context).running.set(false);
            if (*failure).is_some() {
                return R::default();
            }
            match result {
                Ok(result) => result,
                Err(error) => {
                    *failure = Some(error);
                    R::default()
                }
            }
        }
    }

    fn finish(self) -> Result<(), RuntimeError> {
        if let Some(error) = self.failure.into_inner() {
            return Err(error);
        }
        if self.wrong_thread.load(std::sync::atomic::Ordering::Acquire) {
            return Err(RuntimeError::ForeignCallbackThread);
        }
        Ok(())
    }
}
