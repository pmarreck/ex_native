//! Building a program's executable from its generated Rust: with the
//! SDK's toolchain, or with Nix and the application builder the
//! compiler was built with.

use crate::analysis::Capability;
use crate::analysis::{self, Target};
use crate::command_line::{ApplicationProfile, CrossTarget, LinkTarget};
use crate::diagnostic::Diagnostic;
use crate::{
    Failure, build_error, bundled_path, emit, internal, invocation, map_order,
    runtime_alternatives, toolchain,
};
use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The directory of the core_math_rs sources that a program calling a
/// transcendental `:math` function builds: the SDK's, else
/// `EXN_CORE_MATH_SOURCE`, else the one the packaged compiler was built
/// with. The compiler does not carry them, so that a new core_math_rs pin
/// changes only the programs that use it
/// (docs/decisions/0014-correctly-rounded-math.md).
pub(crate) fn core_math_source(
    program: &analysis::Program,
    sdk: Option<&toolchain::Toolchain>,
) -> Result<Option<PathBuf>, Failure> {
    if !program.uses_math_library(analysis::MathLibrary::CoreMath) {
        return Ok(None);
    }
    let source = match sdk {
        Some(sdk) => Some(sdk.core_math()?),
        None => env::var_os("EXN_CORE_MATH_SOURCE")
            .map(PathBuf::from)
            .or_else(|| option_env!("EXN_CORE_MATH_SOURCE").map(PathBuf::from)),
    };
    source.map(Some).ok_or_else(|| {
        build_error(
            "this program calls a transcendental :math function, which needs the core_math_rs \
             sources: set EXN_CORE_MATH_SOURCE to their directory",
        )
    })
}

pub(crate) fn build(
    program: &analysis::Program,
    path: &Path,
    options: toolchain::BuildOptions<'_>,
    sdk: Option<&toolchain::Toolchain>,
    json: bool,
    preference: runtime_alternatives::Preference,
) -> Result<Vec<u8>, Failure> {
    let toolchain::BuildOptions {
        profile,
        link_target,
        workers,
        archives,
    } = options;
    let dynamic = link_target == LinkTarget::Dynamic;
    if program.uses_tls() && matches!(link_target, LinkTarget::Cross(_)) {
        return Err((
            1,
            Diagnostic::error(
                "EXN-TLS",
                "ExNative does not yet support native :ssl on WASI and Windows targets",
            ),
        ));
    }
    if !dynamic && !program.shared_foreign.is_empty() {
        return Err((
            1,
            Diagnostic::error(
                "EXN-FFI",
                "building a program with shared C calls requires --dynamic",
            ),
        ));
    }
    let parent = path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let _output_directory = if sdk.is_none() {
        let directory = fs::File::open(parent)
            .map_err(|error| build_error(format!("cannot open {}: {error}", parent.display())))?;
        directory
            .lock()
            .map_err(|error| build_error(format!("cannot lock {}: {error}", parent.display())))?;
        Some(directory)
    } else {
        None
    };

    match fs::symlink_metadata(path) {
        Ok(_) => {
            return Err(build_error(format!(
                "output already exists at {}",
                path.display()
            )));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(build_error(format!(
                "cannot inspect {}: {error}",
                path.display()
            )));
        }
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "native only: the WASI compiler refuses build before this point"
    )]
    let scratch = tempfile::tempdir().map_err(internal)?;
    let small_allocator = profile == ApplicationProfile::Small
        && program.target == Target::Native
        && (program.updates_maps()
            || program
                .reachability
                .capabilities
                .contains_key(&Capability::ENUM_MAP_JOIN));
    let core_math = core_math_source(program, sdk)?;
    // The emitter can add profile-specific dependencies. Use the report
    // that went into this build, and return it only after linking succeeds.
    let report = emit::package(
        program,
        scratch.path(),
        small_allocator,
        profile,
        preference,
        map_order::MapOrder::default(),
        core_math.as_deref(),
    )
    .map_err(internal)?;
    if let Some(sdk) = sdk {
        let options = toolchain::BuildOptions {
            profile,
            link_target,
            workers,
            archives,
        };
        sdk.build(program, scratch, path, parent, options, json)?;
        return Ok(report);
    }
    let builder = option_env!("EXN_APP_BUILDER")
        .and_then(|path| bundled_path("EXN_APP_BUILDER", Some(path)))
        .ok_or_else(|| {
            invocation("cannot locate the ExNative toolchain or development application builder")
        })?;
    let mut command = Command::new("nix");
    command
        .args(["build", "--file"])
        .arg(builder)
        .args(["--argstr", "srcDir"])
        .arg(scratch.path())
        .args([
            "--arg",
            "bigint",
            if program.uses_bigint() {
                "true"
            } else {
                "false"
            },
        ])
        .args([
            "--arg",
            "graphemes",
            if program.uses_graphemes() {
                "true"
            } else {
                "false"
            },
        ])
        .args([
            "--arg",
            "regex",
            if program.uses_regex() {
                "true"
            } else {
                "false"
            },
        ])
        .args([
            "--arg",
            "regexJit",
            if program.uses_regex_jit() {
                "true"
            } else {
                "false"
            },
        ])
        .args([
            "--arg",
            "floatText",
            if program.links_float_text() {
                "true"
            } else {
                "false"
            },
        ])
        .args([
            "--arg",
            "math",
            if program.uses_math() { "true" } else { "false" },
        ])
        .args([
            "--arg",
            "network",
            if program.uses_network() {
                "true"
            } else {
                "false"
            },
        ])
        .args([
            "--arg",
            "libcRuntime",
            if program.uses_local_calendar() {
                "true"
            } else {
                "false"
            },
        ])
        .args([
            "--arg",
            "actors",
            if program.target == Target::Actor {
                "true"
            } else {
                "false"
            },
        ])
        .args([
            "--arg",
            "small",
            if profile == ApplicationProfile::Small {
                "true"
            } else {
                "false"
            },
        ])
        .args([
            "--arg",
            "smallAllocator",
            if small_allocator { "true" } else { "false" },
        ])
        .args([
            "--arg",
            "fast",
            if profile == ApplicationProfile::Fast {
                "true"
            } else {
                "false"
            },
        ])
        .args(["--arg", "dynamic", if dynamic { "true" } else { "false" }])
        .args([
            "--arg",
            "release",
            if profile == ApplicationProfile::Debug {
                "false"
            } else {
                "true"
            },
            "--out-link",
        ])
        .arg(path);
    if program.uses_tls() {
        command.args(["--arg", "tls", "true"]);
    }
    match link_target {
        LinkTarget::Cross(CrossTarget::Wasi) => {
            command.args(["--arg", "wasi", "true"]);
        }
        LinkTarget::Cross(target @ (CrossTarget::WindowsAmd64 | CrossTarget::WindowsArm64)) => {
            command.args(["--argstr", "windows", target.platform()]);
        }
        LinkTarget::Host | LinkTarget::Dynamic => {}
    }
    if let Some(workers) = workers {
        command
            .args(["--argstr", "actorWorkers"])
            .arg(workers.to_string());
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "native only: the WASI compiler refuses build before this point"
    )]
    let archive_storage = (!program.foreign.is_empty() && !archives.is_empty())
        .then(tempfile::tempdir)
        .transpose()
        .map_err(internal)?;
    if let Some(storage) = &archive_storage {
        let archives = archives
            .iter()
            .enumerate()
            .map(|(index, path)| {
                static_archive(path, &storage.path().join(format!("lib-{index}.a")))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let encoded = serde_json::to_string(&archives).map_err(internal)?;
        command.args(["--argstr", "cArchivesJson", &encoded]);
    }
    let status = if json {
        command.output().map(|output| {
            if !output.stderr.is_empty() {
                let mut detail = Diagnostic::error(
                    "EXN-NIX-OUTPUT",
                    String::from_utf8_lossy(&output.stderr).trim_end(),
                );
                detail.severity = "info".into();
                detail.print(true);
            }
            output.status
        })
    } else {
        command.status()
    }
    .map_err(|error| build_error(format!("cannot start the Nix application build: {error}")))?;
    if !status.success() {
        let evidence = scratch.keep();
        return Err(build_error(format!(
            "Nix application build failed. Generated Rust and source map are in {}",
            evidence.display()
        )));
    }
    if !path.is_file() {
        return Err(internal(format!(
            "Nix completed without the requested executable at {}",
            path.display()
        )));
    }
    Ok(report)
}

pub(crate) fn static_archive(path: &Path, output: &Path) -> Result<String, Failure> {
    let metadata = fs::metadata(path).map_err(|error| {
        build_error(format!(
            "cannot inspect C archive {}: {error}",
            path.display()
        ))
    })?;
    if !metadata.is_file() {
        return Err(build_error(format!(
            "expected a static archive at {}",
            path.display()
        )));
    }
    let mut file = fs::File::open(path).map_err(|error| {
        build_error(format!("cannot open C archive {}: {error}", path.display()))
    })?;
    let mut signature = [0; 8];
    file.read_exact(&mut signature).map_err(|error| {
        build_error(format!("cannot read C archive {}: {error}", path.display()))
    })?;
    if &signature != b"!<arch>\n" {
        return Err(build_error(format!(
            "expected a static archive at {}",
            path.display()
        )));
    }
    let mut staged = fs::File::create(output).map_err(internal)?;
    staged.write_all(&signature).map_err(internal)?;
    io::copy(&mut file, &mut staged).map_err(|error| {
        build_error(format!(
            "cannot stage C archive {}: {error}",
            path.display()
        ))
    })?;
    output
        .to_path_buf()
        .into_os_string()
        .into_string()
        .map_err(|_| build_error("temporary C archive path must be UTF-8"))
}
