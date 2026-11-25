mod shared_library {
    use super::RuntimeError;
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::ffi::{CStr, CString, c_char, c_int, c_void};
    use std::ptr::NonNull;

    unsafe extern "C" {
        fn dlopen(path: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn dlerror() -> *const c_char;
    }

    struct Library {
        handle: NonNull<c_void>,
        symbols: BTreeMap<&'static [u8], NonNull<c_void>>,
    }

    // Keep every loaded handle alive through process exit. A callback or C
    // initializer can reenter the loader, so release the cache borrow before
    // calling any function in the platform loader.
    thread_local! {
        static LIBRARIES: RefCell<BTreeMap<Box<[u8]>, Library>> = RefCell::new(BTreeMap::new());
    }

    fn loader_detail() -> Option<String> {
        let error = unsafe { dlerror() };
        if error.is_null() {
            return None;
        }
        // The loader owns this text until the next call on the same thread.
        Some(
            unsafe { CStr::from_ptr(error) }
                .to_string_lossy()
                .into_owned(),
        )
    }

    fn open(path: &[u8]) -> Result<NonNull<c_void>, RuntimeError> {
        let name = CString::new(path).map_err(|_| {
            RuntimeError::RaisedArgument(b"C shared library path contains a NUL byte".to_vec())
        })?;
        const RTLD_NOW_LOCAL: c_int = 2;
        // The C string remains live for the whole platform call.
        let handle = unsafe { dlopen(name.as_ptr(), RTLD_NOW_LOCAL) };
        NonNull::new(handle).ok_or_else(|| {
            let detail = loader_detail().unwrap_or_else(|| "unknown loader error".into());
            let path = String::from_utf8_lossy(path);
            RuntimeError::Raised(
                format!("could not load C library {path:?}: {detail}").into_bytes(),
            )
        })
    }

    pub(super) fn symbol(path: &[u8], name: &'static [u8]) -> Result<*mut c_void, RuntimeError> {
        let cached = LIBRARIES.with_borrow(|cache| {
            cache
                .get(path)
                .map(|library| (library.handle, library.symbols.get(name).copied()))
        });
        let handle = match cached {
            Some((_, Some(symbol))) => return Ok(symbol.as_ptr()),
            Some((handle, None)) => handle,
            None => {
                let handle = open(path)?;
                LIBRARIES.with_borrow_mut(|cache| {
                    cache
                        .entry(path.into())
                        .or_insert_with(|| Library {
                            handle,
                            symbols: BTreeMap::new(),
                        })
                        .handle
                })
            }
        };
        let name_cstr = CStr::from_bytes_with_nul(name).expect("validated C symbol");
        loader_detail();
        // Both the library handle and the complete symbol name are live here.
        let found = unsafe { dlsym(handle.as_ptr(), name_cstr.as_ptr()) };
        let detail = loader_detail();
        match (NonNull::new(found), detail) {
            (Some(address), None) => {
                LIBRARIES.with_borrow_mut(|cache| {
                    cache
                        .get_mut(path)
                        .expect("library is cached")
                        .symbols
                        .insert(name, address);
                });
                Ok(address.as_ptr())
            }
            (_, detail) => {
                let symbol = name_cstr.to_string_lossy();
                let path = String::from_utf8_lossy(path);
                let detail = detail.unwrap_or_else(|| "null function address".into());
                Err(RuntimeError::Raised(
                    format!("could not resolve C symbol {symbol:?} in library {path:?}: {detail}")
                        .into_bytes(),
                ))
            }
        }
    }
}
