//! Copy the same safe adapter the OTP interop checks exercise. The
//! compiler itself has no Cargo dependency on Rustls or its provider.
use std::{fs, io, path::Path};

pub(super) const LOCK: &str = include_str!("../../../exnative-tls/Cargo.lock");
pub(super) const DEPENDENCY: &str = r#"exnative-tls = { path = "exnative-tls" }"#;

pub(super) fn write_sources(directory: &Path) -> io::Result<()> {
    let root = directory.join("exnative-tls");
    let src = root.join("src");
    fs::create_dir_all(&src)?;
    let manifest = include_str!("../../../exnative-tls/Cargo.toml");
    let (package, dependencies) = manifest
        .split_once("\n[workspace]\n")
        .ok_or_else(|| io::Error::other("missing TLS workspace boundary"))?;
    fs::write(root.join("Cargo.toml"), [package, dependencies].concat())?;
    macro_rules! copy {
        ($($module:literal),+ $(,)?) => {
            $(fs::write(
                src.join(concat!($module, ".rs")),
                include_str!(concat!("../../../exnative-tls/src/", $module, ".rs")),
            )?;)+
        };
    }
    copy!("lib", "certificate", "owner", "server", "stream", "verify");
    Ok(())
}
