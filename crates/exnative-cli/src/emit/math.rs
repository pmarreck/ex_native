//! The Cargo dependencies of the `:math` libraries, and the sources of
//! core_math_rs that a generated project builds
//! (docs/decisions/0014-correctly-rounded-math.md).

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;

use crate::analysis::{COMPUTED_MATH, MathCall, MathLibrary};

/// libm computes only exact operations: `ceil`, `floor`, `fmod`, `sqrt`, and
/// core_math_rs's fused multiply-add where the target has no instruction for
/// it. Its default `arch` feature uses the target's instructions for them,
/// which return the same bits as its portable code.
const LIBM_DEPENDENCY: &str = r#"libm = "=0.2.16""#;

/// The directory of a generated project that holds core_math_rs.
const CORE_MATH_DIRECTORY: &str = "core_math_rs";
const CORE_MATH_DEPENDENCY: &str = r#"core_math_rs = { path = "core_math_rs" }"#;
const CORE_MATH_LOCK: &str = include_str!("../runtime/Cargo.core_math.lock");

/// core_math_rs builds at opt-level 3 even in a program built for size: at
/// opt-level "s" it ran 4 to 26 percent behind the CORE-MATH C.
const CORE_MATH_PROFILE: &str = "\n[profile.release.package.core_math_rs]\nopt-level = 3\n";

/// The files of core_math_rs a generated project carries: its manifest, its
/// LICENSE, the NOTICE of CORE-MATH's copyright notices, and its sources.
const CORE_MATH_FILES: [&str; 3] = ["Cargo.toml", "LICENSE", "NOTICE"];
const CORE_MATH_SOURCES: &str = "src";

/// The core_math_rs functions whose accurate path can fail to establish the
/// rounding of a result. The program calls their checked forms (`try_atan2`,
/// `try_pow`) and raises ArithmeticError on such an input rather than return
/// a result that may be off by an ulp, where BEAM returns a float (owner
/// decision, 2026-12-08; docs/decisions/0014-correctly-rounded-math.md).
const CHECKED: &[&str] = &["atan2", "pow"];

/// The Rust expression that computes a call from its f64 arguments, inside a
/// function that returns `Result<_, RuntimeError>`.
pub(super) fn call(call: MathCall, arguments: &[String]) -> String {
    let arguments = arguments.join(", ");
    let function = call.function;
    match call.library {
        MathLibrary::Libm => format!("libm::{function}({arguments})"),
        MathLibrary::CoreMath if CHECKED.contains(&function) => format!(
            "match core_math_rs::try_{function}({arguments}) {{ Ok(value) => value, \
             Err(_) => return Err(RuntimeError::Arithmetic) }}"
        ),
        MathLibrary::CoreMath => format!("core_math_rs::{function}({arguments})"),
    }
}

/// The package name, manifest line and lock fragment of a library.
pub(super) fn dependency(library: MathLibrary) -> (&'static str, &'static str, &'static str) {
    match library {
        MathLibrary::Libm => (
            "libm",
            LIBM_DEPENDENCY,
            include_str!("../runtime/Cargo.math.lock"),
        ),
        MathLibrary::CoreMath => ("core_math_rs", CORE_MATH_DEPENDENCY, CORE_MATH_LOCK),
    }
}

/// The manifest tables a library adds after the dependencies.
pub(super) fn profile(library: MathLibrary) -> &'static str {
    match library {
        MathLibrary::Libm => "",
        MathLibrary::CoreMath => CORE_MATH_PROFILE,
    }
}

/// The directory of core_math_rs's sources at the revision ExNative pins,
/// which the build environment provides (an SDK's layout, or
/// `EXN_CORE_MATH_SOURCE`).
fn port(core_math: Option<&Path>) -> io::Result<&Path> {
    core_math.ok_or_else(|| {
        io::Error::other(
            "this program calls a transcendental :math function, which needs the \
             core_math_rs sources: set EXN_CORE_MATH_SOURCE to their directory",
        )
    })
}

/// Checks the sources a library needs before anything is written.
pub(super) fn check_sources(library: MathLibrary, core_math: Option<&Path>) -> io::Result<()> {
    match library {
        MathLibrary::Libm => Ok(()),
        MathLibrary::CoreMath => check_port(port(core_math)?),
    }
}

/// Writes the sources a library needs into a generated project, after
/// [`check_sources`].
pub(super) fn write_sources(
    library: MathLibrary,
    directory: &Path,
    core_math: Option<&Path>,
) -> io::Result<()> {
    match library {
        MathLibrary::Libm => Ok(()),
        MathLibrary::CoreMath => {
            let source = port(core_math)?;
            let root = directory.join(CORE_MATH_DIRECTORY);
            fs::create_dir(&root)?;
            for name in CORE_MATH_FILES {
                fs::copy(source.join(name), root.join(name))?;
            }
            copy_tree(
                &source.join(CORE_MATH_SOURCES),
                &root.join(CORE_MATH_SOURCES),
            )
        }
    }
}

/// Refuses a core_math_rs directory that is not the port this compiler was
/// written against: another version than its lock fragment names, a missing
/// notice, a routed function it does not export, or a set of checked forms
/// that differs from the ones this compiler calls.
fn check_port(source: &Path) -> io::Result<()> {
    let refuse = |reason: String| {
        Err(io::Error::other(format!(
            "{} is not the core_math_rs this compiler pins: {reason}",
            source.display()
        )))
    };
    let read = |name: &str| {
        let path = source.join(name);
        fs::read_to_string(&path)
            .map_err(|error| io::Error::other(format!("cannot read {}: {error}", path.display())))
    };
    let manifest = read("Cargo.toml")?;
    let version = manifest
        .lines()
        .find_map(|line| line.strip_prefix("version = "))
        .unwrap_or_default()
        .trim_matches('"');
    if !manifest
        .lines()
        .any(|line| line == "name = \"core_math_rs\"")
        || !CORE_MATH_LOCK.contains(&format!(
            "name = \"core_math_rs\"\nversion = \"{version}\"\n"
        ))
    {
        return refuse(format!("its manifest names version {version}"));
    }
    for notice in ["LICENSE", "NOTICE"] {
        if read(notice)?.trim().is_empty() {
            return refuse(format!("its {notice} is empty"));
        }
    }
    let library = read("src/lib.rs")?;
    let exported = exports(&library);
    let missing: Vec<_> = COMPUTED_MATH
        .iter()
        .filter(|(_, _, call)| call.library == MathLibrary::CoreMath)
        .map(|(_, _, call)| call.function)
        .filter(|function| !exported.contains(function))
        .collect();
    if !missing.is_empty() {
        return refuse(format!("it does not export {}", missing.join(", ")));
    }
    let checked: BTreeSet<_> = exported
        .iter()
        .filter_map(|name| name.strip_prefix("try_"))
        .collect();
    if checked != CHECKED.iter().copied().collect::<BTreeSet<_>>() {
        return refuse(format!(
            "its checked forms are try_{}, and this compiler calls try_{}",
            checked.into_iter().collect::<Vec<_>>().join(", try_"),
            CHECKED.join(", try_")
        ));
    }
    Ok(())
}

/// The names the `pub use` lines of a library root export.
fn exports(library: &str) -> BTreeSet<&str> {
    library
        .lines()
        .filter_map(|line| line.strip_prefix("pub use "))
        .filter_map(|path| path.rsplit_once("::"))
        .flat_map(|(_, names)| {
            names
                .trim_end_matches(';')
                .trim_matches(['{', '}'])
                .split(',')
                .map(str::trim)
        })
        .collect()
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::sandbox;

    const LIBRARY: &str = "pub use acos::acos;\npub use acosh::acosh;\npub use asin::asin;\n\
        pub use asinh::asinh;\npub use atan::atan;\npub use atan2::{atan2, try_atan2};\n\
        pub use atanh::atanh;\npub use cos::cos;\npub use cosh::cosh;\npub use erf::erf;\n\
        pub use erfc::erfc;\npub use exp::exp;\npub use fma::HARDWARE_FMA;\npub use log::log;\n\
        pub use log2::log2;\npub use log10::log10;\npub use pow::{pow, try_pow};\n\
        pub use sin::sin;\npub use sinh::sinh;\npub use tan::tan;\npub use tanh::tanh;\n";

    /// A stand-in for the port: its manifest, notices and library root.
    fn port(manifest: &str, library: &str) -> tempfile::TempDir {
        let port = sandbox();
        fs::write(port.path().join("Cargo.toml"), manifest).unwrap();
        fs::write(port.path().join("LICENSE"), "MIT License\n").unwrap();
        fs::write(
            port.path().join("NOTICE"),
            "Copyright (c) 2026 A. N. Author\n",
        )
        .unwrap();
        fs::create_dir_all(port.path().join("src/atan2")).unwrap();
        fs::write(port.path().join("src/lib.rs"), library).unwrap();
        fs::write(port.path().join("src/atan2/mod.rs"), "// atan2\n").unwrap();
        port
    }

    const MANIFEST: &str = "[package]\nname = \"core_math_rs\"\nversion = \"0.1.0\"\n";

    fn write(source: &Path) -> io::Result<tempfile::TempDir> {
        let project = sandbox();
        check_sources(MathLibrary::CoreMath, Some(source))?;
        write_sources(MathLibrary::CoreMath, project.path(), Some(source))?;
        Ok(project)
    }

    fn refusal(source: &Path) -> String {
        write(source)
            .expect_err("the port was accepted")
            .to_string()
    }

    #[test]
    fn copies_the_manifest_notices_and_sources() {
        let source = port(MANIFEST, LIBRARY);
        let project = write(source.path()).expect("the port was refused");
        let root = project.path().join(CORE_MATH_DIRECTORY);
        for name in [
            "Cargo.toml",
            "LICENSE",
            "NOTICE",
            "src/lib.rs",
            "src/atan2/mod.rs",
        ] {
            assert_eq!(
                fs::read(root.join(name)).unwrap(),
                fs::read(source.path().join(name)).unwrap(),
                "{name}"
            );
        }
    }

    #[test]
    fn libm_needs_no_sources() {
        let project = sandbox();
        check_sources(MathLibrary::Libm, None).unwrap();
        write_sources(MathLibrary::Libm, project.path(), None).unwrap();
        assert_eq!(fs::read_dir(project.path()).unwrap().count(), 0);
    }

    #[test]
    fn refuses_a_missing_port() {
        let error = check_sources(MathLibrary::CoreMath, None).unwrap_err();
        assert!(
            error.to_string().contains("EXN_CORE_MATH_SOURCE"),
            "{error}"
        );
    }

    #[test]
    fn refuses_another_version() {
        let source = port(&MANIFEST.replace("0.1.0", "0.2.0"), LIBRARY);
        assert!(refusal(source.path()).contains("names version 0.2.0"));
    }

    #[test]
    fn refuses_a_port_without_its_notice() {
        let source = port(MANIFEST, LIBRARY);
        fs::remove_file(source.path().join("NOTICE")).unwrap();
        assert!(write(source.path()).is_err());
        fs::write(source.path().join("NOTICE"), "\n").unwrap();
        assert!(refusal(source.path()).contains("its NOTICE is empty"));
    }

    #[test]
    fn refuses_a_port_missing_a_routed_function() {
        let source = port(MANIFEST, &LIBRARY.replace("pub use erf::erf;\n", ""));
        assert!(refusal(source.path()).contains("does not export erf"));
    }

    #[test]
    fn refuses_checked_forms_this_compiler_does_not_call() {
        let source = port(
            MANIFEST,
            &LIBRARY.replace("pub use exp::exp;", "pub use exp::{exp, try_exp};"),
        );
        assert!(refusal(source.path()).contains("try_atan2, try_exp, try_pow"));
        let source = port(MANIFEST, &LIBRARY.replace("{pow, try_pow}", "pow"));
        assert!(refusal(source.path()).contains("checked forms are try_atan2,"));
    }

    #[test]
    fn checked_calls_raise_on_an_unproven_rounding() {
        let call = |function| {
            super::call(
                MathCall {
                    library: MathLibrary::CoreMath,
                    function,
                },
                &["y".into(), "x".into()],
            )
        };
        assert_eq!(
            call("atan2"),
            "match core_math_rs::try_atan2(y, x) { Ok(value) => value, \
             Err(_) => return Err(RuntimeError::Arithmetic) }"
        );
        assert_eq!(call("exp"), "core_math_rs::exp(y, x)");
    }
}
