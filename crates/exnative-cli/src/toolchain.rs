use crate::command_line::{ApplicationProfile, CrossTarget, LinkTarget};
use crate::program_build::static_archive;
use crate::{Failure, analysis::Program, build_error, internal};
use serde::Deserialize;
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::num::NonZeroUsize;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use tempfile::{NamedTempFile, TempDir};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Layout {
    version: u32,
    // Older v1 SDKs included a VM. Only the legacy compiler needs its paths.
    #[cfg_attr(feature = "independent", serde(default))]
    frontend: PathBuf,
    #[cfg_attr(feature = "independent", serde(default))]
    elixir: PathBuf,
    #[cfg_attr(feature = "independent", serde(default))]
    erlang_bin: PathBuf,
    cargo: PathBuf,
    rustc: PathBuf,
    vendor: PathBuf,
    /// The core_math_rs sources that programs calling a transcendental
    /// `:math` function build.
    core_math: PathBuf,
    native: Target,
    dynamic: Option<Target>,
    wasi: Option<Target>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    triple: String,
    rustflags: Vec<String>,
    linker: Option<PathBuf>,
    dlltool: Option<PathBuf>,
    pcre2: Option<PathBuf>,
    // Separate archive so ordinary regex programs keep their bytecode-only
    // footprint. Older SDKs have only the interpreter.
    pcre2_jit: Option<PathBuf>,
    tls: Option<PathBuf>,
    ryu: Option<PathBuf>,
    small_sysroot: Option<PathBuf>,
    fast_allocator: Option<PathBuf>,
}

pub struct Toolchain {
    root: PathBuf,
    layout: Layout,
}

pub struct BuildOptions<'a> {
    pub profile: ApplicationProfile,
    pub link_target: LinkTarget,
    pub workers: Option<NonZeroUsize>,
    pub archives: &'a [PathBuf],
}

impl Toolchain {
    pub(crate) fn regex_fallback_target(&self, target: LinkTarget) -> Option<&str> {
        let target = match target {
            LinkTarget::Host => &self.layout.native,
            LinkTarget::Dynamic => self.layout.dynamic.as_ref()?,
            LinkTarget::Cross(_) => return None,
        };
        target.pcre2_jit.is_none().then_some(target.triple.as_str())
    }

    pub fn discover() -> io::Result<Option<Self>> {
        let executable = env::current_exe()?;
        let Some(bin) = executable.parent() else {
            return Ok(None);
        };
        let root = bin.join("../lib/exnative");
        let manifest = root.join("toolchain.json");
        let contents = match fs::read(&manifest) {
            Ok(contents) => contents,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let layout: Layout = serde_json::from_slice(&contents)?;
        if layout.version != 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "{} uses unsupported toolchain version {}",
                    manifest.display(),
                    layout.version
                ),
            ));
        }
        Ok(Some(Self { root, layout }))
    }

    fn path(&self, relative: &Path) -> Result<PathBuf, Failure> {
        if relative.as_os_str().is_empty()
            || relative
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
        {
            return Err(build_error(format!(
                "expected a relative toolchain path, got {}",
                relative.display()
            )));
        }
        Ok(self.root.join(relative))
    }

    pub fn frontend(&self) -> Result<(PathBuf, PathBuf, PathBuf), Failure> {
        Ok((
            self.path(&self.layout.frontend)?,
            self.path(&self.layout.elixir)?,
            self.path(&self.layout.erlang_bin)?,
        ))
    }

    pub fn core_math(&self) -> Result<PathBuf, Failure> {
        self.path(&self.layout.core_math)
    }

    pub fn has_native_float_archive(&self) -> bool {
        self.layout
            .native
            .ryu
            .as_deref()
            .and_then(|directory| self.path(directory).ok())
            .is_some_and(|directory| directory.join("libexnative_float_short.a").is_file())
    }

    pub fn build(
        &self,
        program: &Program,
        package: TempDir,
        output: &Path,
        parent: &Path,
        options: BuildOptions<'_>,
        json: bool,
    ) -> Result<(), Failure> {
        let BuildOptions {
            profile,
            link_target,
            workers,
            archives,
        } = options;
        let target = match link_target {
            LinkTarget::Host => &self.layout.native,
            LinkTarget::Dynamic => self.layout.dynamic.as_ref().ok_or_else(|| {
                build_error("the toolchain does not include a dynamic application target")
            })?,
            LinkTarget::Cross(CrossTarget::Wasi) => self.layout.wasi.as_ref().ok_or_else(|| {
                build_error("the toolchain does not include a wasm32-wasip1 application target")
            })?,
            LinkTarget::Cross(target @ (CrossTarget::WindowsAmd64 | CrossTarget::WindowsArm64)) => {
                return Err(build_error(format!(
                    "the portable toolchain does not include a {} application target",
                    target.platform()
                )));
            }
        };
        let triple = &target.triple;
        if !triple.contains('-')
            || !triple
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        {
            return Err(build_error(format!("invalid toolchain target {triple:?}")));
        }
        let directory = package.path();
        let mut rustflags = target.rustflags.clone();
        if let Some(linker) = &target.linker {
            rustflags.push(path_flag("-Clinker=", &self.path(linker)?)?);
        }
        if let Some(dlltool) = &target.dlltool {
            rustflags.push(path_flag("-Cdlltool=", &self.path(dlltool)?)?);
        }
        if program.uses_regex() {
            let archive = if program.uses_regex_jit() {
                &target.pcre2_jit
            } else {
                &target.pcre2
            };
            self.library_search(&mut rustflags, archive.as_deref(), "PCRE2")?;
        }
        if program.links_float_text() {
            self.library_search(&mut rustflags, target.ryu.as_deref(), "OTP Ryu")?;
        }
        if !program.foreign.is_empty() {
            for (index, path) in archives.iter().enumerate() {
                let path = static_archive(path, &directory.join(format!("library-{index}.a")))?;
                rustflags.push(format!("-Clink-arg={path}"));
            }
        }

        if profile == ApplicationProfile::Fast {
            let allocator = self.required_path(target.fast_allocator.as_deref(), "mimalloc")?;
            rustflags.push(path_flag("-Clink-arg=", &allocator)?);
            let mut source = OpenOptions::new()
                .append(true)
                .open(directory.join("src/main.rs"))
                .map_err(internal)?;
            source
                .write_all(include_bytes!("runtime/mimalloc.rs"))
                .map_err(internal)?;
        }
        let cargo_home = directory.join("cargo-home");
        fs::create_dir(&cargo_home).map_err(internal)?;
        let vendor = self.path(&self.layout.vendor)?;
        let mut config = format!(
            "[source.crates-io]\nreplace-with = \"vendored\"\n[source.vendored]\ndirectory = {}\n",
            serde_json::to_string(&vendor).map_err(internal)?
        );
        if program.uses_tls() {
            // Keep these in sync with the verified build script output in
            // nix/tls-provider.nix. Cargo will skip the C and assembly build.
            let provider = self.required_path(target.tls.as_deref(), "AWS-LC for native :ssl")?;
            let lib = provider.join("lib");
            if !lib.join("libaws_lc_0_48_0_crypto.a").is_file() {
                return Err(build_error("missing AWS-LC archive for native :ssl"));
            }
            config.push_str(&format!(
                include_str!("tls-links.toml.in"),
                triple = triple,
                search = serde_json::to_string(&path_flag("native=", &lib)?).map_err(internal)?,
                include = serde_json::to_string(&provider.join("include")).map_err(internal)?
            ));
        }
        fs::write(cargo_home.join("config.toml"), config).map_err(internal)?;
        rustflags.push(format!(
            "{}=/exnative-vendor",
            path_flag("--remap-path-prefix=", &vendor)?
        ));
        rustflags.push(format!(
            "{}=/exnative-generated",
            path_flag("--remap-path-prefix=", directory)?
        ));
        let build_dir = directory.join("target");
        let mut command = Command::new(self.path(&self.layout.cargo)?);
        command
            .current_dir(directory)
            .env("CARGO_HOME", cargo_home)
            .env("CARGO_TARGET_DIR", &build_dir)
            .env("RUSTC", self.path(&self.layout.rustc)?)
            .env_remove("RUSTC_WRAPPER")
            .env_remove("RUSTC_WORKSPACE_WRAPPER")
            .env_remove("EXN_ACTOR_DEFAULT_WORKERS");
        if let Some(workers) = workers {
            command.env("EXN_ACTOR_DEFAULT_WORKERS", workers.to_string());
        }
        if profile == ApplicationProfile::Small {
            let sysroot =
                self.required_path(target.small_sysroot.as_deref(), "small Rust sysroot")?;
            rustflags.push(path_flag("--sysroot=", &sysroot)?);
            command
                .args(["-Z", "panic-immediate-abort"])
                .env("CARGO_PROFILE_RELEASE_PANIC", "immediate-abort");
        }
        if rustflags.iter().any(|flag| flag.contains('\u{1f}')) {
            return Err(build_error(
                "Rust flags and build paths must not contain a unit separator",
            ));
        }
        command
            .env("CARGO_ENCODED_RUSTFLAGS", rustflags.join("\u{1f}"))
            .args(["build", "--frozen", "--target", triple]);
        let mode = if profile == ApplicationProfile::Debug {
            "debug"
        } else {
            command.arg("--release");
            "release"
        };
        let status = if json {
            command.output().map(|result| {
                if !result.stderr.is_empty() {
                    let mut diagnostic = crate::Diagnostic::error(
                        "EXN-CARGO-OUTPUT",
                        String::from_utf8_lossy(&result.stderr).trim_end(),
                    );
                    diagnostic.severity = "info".into();
                    diagnostic.print(true);
                }
                result.status
            })
        } else {
            command.status()
        }
        .map_err(|error| build_error(format!("cannot start pinned Cargo: {error}")))?;
        if !status.success() {
            let evidence = package.keep();
            return Err(build_error(format!(
                "application build failed. Generated Rust and source map are in {}",
                evidence.display()
            )));
        }
        let artifact = build_dir
            .join(triple)
            .join(mode)
            .join(if triple.contains("-windows-") {
                "exnative-application.exe"
            } else if triple.starts_with("wasm") {
                "exnative-application.wasm"
            } else {
                "exnative-application"
            });
        let staged = NamedTempFile::new_in(parent)
            .map_err(|error| build_error(format!("cannot stage {}: {error}", output.display())))?;
        fs::copy(&artifact, staged.path())
            .map_err(|error| build_error(format!("cannot copy {}: {error}", artifact.display())))?;
        staged.persist_noclobber(output).map_err(|error| {
            build_error(format!(
                "cannot publish {}: {}",
                output.display(),
                error.error
            ))
        })?;
        Ok(())
    }

    fn required_path(&self, path: Option<&Path>, resource: &str) -> Result<PathBuf, Failure> {
        let path =
            path.ok_or_else(|| build_error(format!("the toolchain does not include {resource}")))?;
        self.path(path)
    }

    fn library_search(
        &self,
        rustflags: &mut Vec<String>,
        path: Option<&Path>,
        resource: &str,
    ) -> Result<(), Failure> {
        rustflags.push(path_flag(
            "-Lnative=",
            &self.required_path(path, resource)?,
        )?);
        Ok(())
    }
}

fn path_flag(prefix: &str, path: &Path) -> Result<String, Failure> {
    let path = path
        .to_str()
        .ok_or_else(|| build_error("Cargo paths must be valid UTF-8"))?;
    Ok(format!("{prefix}{path}"))
}
