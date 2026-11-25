#[derive(Clone, Copy, PartialEq, Eq)]
struct ForeignHandle(*mut std::ffi::c_void);

struct ForeignHandleGuard {
    pointer: std::ptr::NonNull<std::ffi::c_void>,
    release: unsafe extern "C" fn(*mut std::ffi::c_void),
}

impl ForeignHandleGuard {
    fn borrow_handle(&self) -> ForeignHandle {
        ForeignHandle(self.pointer.as_ptr())
    }
}

impl Drop for ForeignHandleGuard {
    fn drop(&mut self) {
        // The scope owns the acquired pointer and has sole access to the release call.
        unsafe { (self.release)(self.pointer.as_ptr()) };
    }
}
