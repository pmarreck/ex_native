//! Helpers the compiler's unit tests share.

use std::path::PathBuf;

/// A temporary directory under EXN_TEST_TMPDIR where set. A WASI test run
/// has no system temporary directory, so `tempfile::tempdir()` panics there;
/// the flake maps a host directory into the sandbox and names it in
/// EXN_TEST_TMPDIR. Clippy refuses the system temporary directory everywhere
/// else (clippy.toml beside this crate's manifest).
pub(crate) fn sandbox() -> tempfile::TempDir {
    #[expect(
        clippy::disallowed_methods,
        reason = "the native fallback when EXN_TEST_TMPDIR is unset"
    )]
    let root = std::env::var_os("EXN_TEST_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    tempfile::tempdir_in(root).expect("test directory")
}
