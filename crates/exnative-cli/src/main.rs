mod analysis;
mod compare;
mod config;
mod contracts;
mod diagnostic;
mod emit;
mod ffi;
mod frontend_vm;
// A runtime template compiled into the compiler for its shared types;
// generated programs use the parts the compiler does not.
#[expect(
    dead_code,
    reason = "runtime template: generated programs use what the compiler does not"
)]
mod inspect_modes;
#[path = "runtime/int_checked.rs"]
mod int_checked;
#[path = "runtime/int_digits.rs"]
mod int_digits;
mod map_order;
#[cfg(test)]
#[expect(
    dead_code,
    reason = "runtime template: generated programs use what the compiler's tests do not"
)]
mod list {
    type ExnListCount = ListLocalCount;
    include!("runtime/list_cell.rs");
    include!("runtime/list.rs");
}
mod numeric;
mod parse_command;
mod parsed;
mod runtime_alternatives;
mod shapes;
#[cfg(test)]
mod test_support;
mod toolchain;
mod type_predicate;
#[cfg(test)]
#[path = "runtime/map.rs"]
#[expect(
    dead_code,
    reason = "generated programs use the template's whole interface; the compiler only tests it"
)]
mod typed_map;
#[cfg(test)]
#[path = "runtime/map_hashed.rs"]
#[expect(
    dead_code,
    reason = "generated programs use the template's whole interface; the compiler only tests it"
)]
mod typed_map_hashed;
#[cfg(test)]
#[path = "runtime/map_sorted.rs"]
#[expect(
    dead_code,
    reason = "generated programs use the template's whole interface; the compiler only tests it"
)]
mod typed_map_sorted;
mod unicode_normalization;
mod wire;
mod work_report;

use analysis::{FunctionId, Target};
use diagnostic::Diagnostic;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read, Write};
use std::num::NonZeroUsize;
#[cfg(unix)]
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
#[cfg(test)]
use std::rc::Rc as ExnShared;

const HELP: &str = "ExNative compiles a static subset of Elixir through Rust.

Usage:
  exn check SOURCE [--native|--actor] [--entry Module.function/0]
  exn build SOURCE [--native|--actor] [--entry Module.function/0] [--release|--small|--fast] [--workers N] [--prefer-safe|--prefer-unsafe|--prefer-default] [--out FILE]
  exn run SOURCE [--native|--actor] [--entry Module.function/0] [--release|--small|--fast] [--workers N] [--prefer-safe|--prefer-unsafe|--prefer-default] [-- ARGS...]
  exn emit-rust SOURCE [--native|--actor] [--entry Module.function/0] [--prefer-safe|--prefer-unsafe|--prefer-default] --out-dir DIRECTORY
  exn explain-reachability SOURCE [--native|--actor] [--entry Module.function/0]
  exn config [PATH] [--native|--actor] [--save|--save-global] [--json]
  exn parse FILE [--tokens] [--compare] [--elixir PATH]
  exn version [--verbose]

exn parse prints the tree ExNative's own parser returns for FILE, or its
syntax error, and its warnings; see exn parse --help.

Options:
  --native, --actor         Short forms of --target native and --target actor
  --save, --persist         Save the settings on this command line to the project's exnative.json
  --save-global, --persist-global
                            Save them to the global config.json instead
  --prefer-safe, --prefer-unsafe, --prefer-default
                           For every runtime part that has a safe and an unsafe
                           implementation, choose that side or its measured
                           default (build, run, emit-rust). Without an option
                           the EXN_PREFER variable (safe, unsafe, default) is
                           used, then the measured default.
  --entry Module.function/0 Override @entry, top-level statements, or public main/0
  --diagnostics human|json   Diagnostic format (default human)
  --release, --debug        Application build profile (default debug)
  --small                  Release profile with a smaller Rust standard library
  --fast                   Optimize for speed and use mimalloc
  --workers N              Worker threads for actor build (default) or run (override)
  --link-static FILE       Link a static archive for reached C declarations
  --dynamic               Enable the glibc shared-library loader for build or run
  --platform PLATFORM     Build or check wasm32-wasip1, mswin-amd64, or mswin-arm64
  --help, --about           Usage and build identity

Actor worker settings can also be set with EXN_WORKER_THREADS.

Settings come from the first of: the command line; the environment
(EXN_TARGET=native|actor); the project's exnative.json, beside mix.exs or
beside a single source file; the global config.json in EXN_CONFIG_DIR,
else $XDG_CONFIG_HOME/exnative or ~/.config/exnative (%APPDATA%\\exnative on
Windows). There is no default target. exn config shows each setting, where
it came from, and where the files live.";

const WASI_HELP: &str = "ExNative compiler for a WASI Preview 1 host.

Usage:
  exn check SOURCE --native --frontend-frame FILE
  exn emit-rust SOURCE --native --frontend-frame FILE --out-dir DIRECTORY
  exn explain-reachability SOURCE --native --frontend-frame FILE
  exn version [--verbose]

Generate the EXNF frame with the pinned Elixir frontend and give the WASI
module access to the source, frame, and output directory. The host links and
runs applications. Use --entry to choose an entry point explicitly and
--diagnostics json for JSON diagnostics.";

/// The usage lines of one command, taken from the help text so that they
/// cannot fall out of step with it, or None for a name the help text does
/// not list.
fn command_usage(command: &str) -> Option<String> {
    let help = if cfg!(target_os = "wasi") {
        WASI_HELP
    } else {
        HELP
    };
    let prefix = format!("  exn {command}");
    let lines: Vec<&str> = help
        .lines()
        .filter(|line| {
            line.strip_prefix(&prefix)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
        })
        .collect();
    (!lines.is_empty()).then(|| {
        format!(
            "Usage:\n{}\n\nexn --help describes every option.",
            lines.join("\n")
        )
    })
}

type Failure = (u8, Diagnostic);

fn main() -> ExitCode {
    let mut args: Vec<_> = env::args_os().skip(1).collect();
    if args.first().is_some_and(|command| command == "adapted") {
        return adapted(args.get(1));
    }
    if args.first().is_some_and(|command| command == "parsed") {
        return parsed::run(&args[1..]);
    }
    let application = args
        .iter()
        .position(|argument| argument == "--")
        .map(|separator| args.split_off(separator));
    // `exn config --json` reports its errors as JSON too.
    let json = args
        .windows(2)
        .any(|pair| pair[0] == "--diagnostics" && pair[1] == "json")
        || (args
            .first()
            .is_some_and(|command| command == "config" || command == "configs")
            && args.iter().any(|argument| argument == "--json"));
    let args = args
        .into_iter()
        .map(|arg| arg.into_string())
        .collect::<Result<Vec<_>, _>>();
    let outcome = match args {
        Ok(args) => with_compiler_stack(|| run(&args, application.as_deref(), json)),
        Err(_) => Err(invocation("expected UTF-8 command arguments")),
    };
    match outcome {
        Ok(status) => status,
        Err((status, diagnostic)) => {
            diagnostic.print(json);
            status.into()
        }
    }
}

/// The stack of the thread that analyzes and emits a program. Analysis
/// recurses over the program's expressions, and a debug build's frames are
/// several times larger than a release build's, so the 8 MB main thread of
/// a debug compiler overflowed on Elixir's 89-case Keyword test fixture. The
/// size is reserved address space; only the pages a program needs are used.
const COMPILER_STACK: usize = 512 * 1024 * 1024;

/// Runs `work` on a thread with `COMPILER_STACK`, or on the current thread
/// where threads cannot be created, such as WASI. A panic in `work` resumes
/// on the calling thread, as if `work` had run there.
fn with_compiler_stack<T: Send>(work: impl FnOnce() -> T + Send) -> T {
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

/// The frontend's capture boundary query. Adapters and process services
/// rejected by the native target require no original library definitions.
fn adapted(path: Option<&std::ffi::OsString>) -> ExitCode {
    let Some(text) = path.and_then(|path| fs::read_to_string(path).ok()) else {
        eprintln!("exn adapted: expected a readable query file");
        return ExitCode::FAILURE;
    };
    let target =
        if env::var_os("EXN_ADAPTER_TARGET").as_deref() == Some(std::ffi::OsStr::new("native")) {
            Target::Native
        } else {
            Target::Actor
        };
    for line in text.lines() {
        if let [module, name, arity] = line.split('\t').collect::<Vec<_>>()[..]
            && let Ok(arity) = arity.parse()
            && analysis::capture_boundary(module, name, arity, target)
        {
            println!("{line}");
        }
    }
    ExitCode::SUCCESS
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Check,
    Build,
    Run,
    Emit,
    Explain,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum ApplicationProfile {
    #[default]
    Debug,
    Release,
    Small,
    Fast,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum LinkTarget {
    #[default]
    Host,
    Dynamic,
    Cross(CrossTarget),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CrossTarget {
    Wasi,
    WindowsAmd64,
    WindowsArm64,
}

impl CrossTarget {
    const ALL: [Self; 3] = [Self::Wasi, Self::WindowsAmd64, Self::WindowsArm64];

    fn platform(self) -> &'static str {
        match self {
            Self::Wasi => "wasm32-wasip1",
            Self::WindowsAmd64 => "mswin-amd64",
            Self::WindowsArm64 => "mswin-arm64",
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Wasi => ".wasm",
            Self::WindowsAmd64 | Self::WindowsArm64 => ".exe",
        }
    }
}

struct Options {
    action: Action,
    target: Target,
    source: PathBuf,
    frontend_frame: Option<PathBuf>,
    entry: Option<FunctionId>,
    output: Option<PathBuf>,
    profile: ApplicationProfile,
    link_target: LinkTarget,
    workers: Option<NonZeroUsize>,
    archives: Vec<PathBuf>,
    /// What --save or --save-global wrote, for the build's report.
    saved: Option<String>,
    preference: runtime_alternatives::Preference,
}

fn run(args: &[String], application: Option<&[OsString]>, json: bool) -> Result<ExitCode, Failure> {
    if application.is_some() && args.first().is_none_or(|command| command != "run") {
        return Err(invocation("arguments after -- require the run command"));
    }
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["--help"] | ["-h"] => {
            println!(
                "{}",
                if cfg!(target_os = "wasi") {
                    WASI_HELP
                } else {
                    HELP
                }
            );
            return Ok(ExitCode::SUCCESS);
        }
        // exn parse describes its own options (parse_command.rs).
        [command, "--help" | "-h"] if *command != "parse" && command_usage(command).is_some() => {
            println!("{}", command_usage(command).unwrap_or_default());
            return Ok(ExitCode::SUCCESS);
        }
        ["--about"] => {
            let platform = option_env!("EXN_BUILD_PLATFORM").unwrap_or("unpackaged");
            let variant = option_env!("EXN_BUILD_VARIANT").unwrap_or("unpackaged");
            let variant = if variant.is_empty() {
                String::new()
            } else {
                format!(" VARIANT={variant}")
            };
            println!(
                "exnative {} ({}) | Elixir to native executables | PF={platform}{variant}",
                env!("CARGO_PKG_VERSION"),
                revision()
            );
            return Ok(ExitCode::SUCCESS);
        }
        [command, ..] if *command == "config" || *command == "configs" => {
            if cfg!(target_os = "wasi") {
                return Err(invocation("the WASI compiler has no configuration files"));
            }
            let output = config::command::run(&args[1..], &|name| env::var_os(name))
                .map_err(configuration)?;
            print!("{output}");
            return Ok(ExitCode::SUCCESS);
        }
        [command, ..] if *command == "parse" => {
            return Ok(parse_command::run(&args[1..], pinned_elixir));
        }
        ["version"] | ["version", "--verbose"] => {
            println!("exnative {} ({})", env!("CARGO_PKG_VERSION"), revision());
            if args.len() == 2 {
                let target = option_env!("EXN_BUILD_TARGET").unwrap_or("unpackaged");
                println!(
                    "Elixir 1.20.5 / OTP 28.5.0.8\nFrontend protocol 1\nAdapter registry 1\nRust nightly-2026-11-15 / {target}"
                );
            }
            return Ok(ExitCode::SUCCESS);
        }
        _ => {}
    }

    let options = parse(args)?;
    if let Some(saved) = &options.saved {
        let mut report = Diagnostic::error("EXN-CONFIG", saved.clone());
        report.severity = "info".into();
        report.print(json);
    }
    let sdk = if cfg!(target_os = "wasi") {
        None
    } else {
        toolchain::Toolchain::discover()
            .map_err(|error| invocation(format!("cannot load the ExNative toolchain: {error}")))?
    };
    let (definitions, script_entry, project) = capture(
        &options.source,
        options.frontend_frame.as_deref(),
        sdk.as_ref(),
        options.entry.as_ref(),
        options.target,
        json,
    )
    .map_err(|(status, error)| (status, error.source_excerpt(&options.source, json)))?;
    let entry = select_entry(options.entry, script_entry, &definitions, &options.source)?;
    let mut program =
        analysis::analyze(&definitions, &project, entry, options.target).map_err(|error| {
            let status = if error.code == "EXN-INTERNAL" { 70 } else { 1 };
            (status, error.source_excerpt(&options.source, json))
        })?;
    if matches!(options.action, Action::Build | Action::Run)
        && options.link_target == LinkTarget::Host
        && options.profile != ApplicationProfile::Small
        && sdk.as_ref().map_or_else(
            || option_env!("EXN_OTP_RYU").is_some_and(|path| Path::new(path).is_file()),
            toolchain::Toolchain::has_native_float_archive,
        )
    {
        program.enable_float_diagnostic_text();
    }
    if program.uses_local_calendar() {
        let unsupported = match options.link_target {
            LinkTarget::Cross(CrossTarget::Wasi) => Some("WASI does not expose the host time zone"),
            LinkTarget::Cross(CrossTarget::WindowsAmd64 | CrossTarget::WindowsArm64) => {
                Some("Windows local time conversion requires a native time zone adapter")
            }
            LinkTarget::Host | LinkTarget::Dynamic if cfg!(windows) => {
                Some("Windows local time conversion requires a native time zone adapter")
            }
            LinkTarget::Host | LinkTarget::Dynamic => None,
        };
        if let Some(message) = unsupported {
            return Err((1, Diagnostic::error("EXN-TARGET", message)));
        }
    }
    if let LinkTarget::Cross(target) = options.link_target {
        if !(program.foreign.is_empty() && program.shared_foreign.is_empty()) {
            return Err((
                1,
                Diagnostic::error("EXN-FFI", "C FFI requires a host application target"),
            ));
        }
        if matches!(
            target,
            CrossTarget::WindowsAmd64 | CrossTarget::WindowsArm64
        ) {
            let library = if program.uses_regex() {
                Some("PCRE2 regular expression")
            } else if program.uses_float_text() {
                Some("OTP Ryu float formatting")
            } else {
                None
            };
            if let Some(library) = library {
                return Err((
                    1,
                    Diagnostic::error(
                        "EXN-TARGET",
                        format!(
                            "{} does not include the {library} runtime",
                            target.platform()
                        ),
                    ),
                ));
            }
        }
    }
    match options.action {
        Action::Check => {}
        Action::Explain => {
            let report = serde_json::to_string_pretty(&program.reachability).map_err(internal)?;
            println!("{report}");
        }
        Action::Emit => {
            let path = options
                .output
                .ok_or_else(|| invocation("emit-rust requires --out-dir"))?;
            fs::create_dir(&path).map_err(|error| {
                build_error(format!("cannot create {}: {error}", path.display()))
            })?;
            let core_math = core_math_source(&program, sdk.as_ref())?;
            emit::package(
                &program,
                &path,
                false,
                ApplicationProfile::Release,
                options.preference,
                map_order::MapOrder::default(),
                core_math.as_deref(),
            )
            .map_err(|error| build_error(format!("cannot emit {}: {error}", path.display())))?;
        }
        Action::Build => {
            let path = match options.output {
                Some(path) => path,
                None => {
                    let stem = options
                        .source
                        .file_stem()
                        .ok_or_else(|| invocation("cannot derive executable name from source"))?;
                    let mut name = stem.to_os_string();
                    if let LinkTarget::Cross(target) = options.link_target {
                        name.push(target.extension());
                    }
                    PathBuf::from(name)
                }
            };
            build(
                &program,
                &path,
                toolchain::BuildOptions {
                    profile: options.profile,
                    link_target: options.link_target,
                    workers: options.workers,
                    archives: &options.archives,
                },
                sdk.as_ref(),
                json,
                options.preference,
            )?;
        }
        Action::Run => {
            #[expect(
                clippy::disallowed_methods,
                reason = "native only: the WASI compiler refuses run before this point"
            )]
            let scratch = tempfile::tempdir().map_err(internal)?;
            let executable = scratch.path().join("application");
            // A run passes its worker count to the program at start instead.
            build(
                &program,
                &executable,
                toolchain::BuildOptions {
                    profile: options.profile,
                    link_target: options.link_target,
                    workers: None,
                    archives: &options.archives,
                },
                sdk.as_ref(),
                json,
                options.preference,
            )?;
            let arguments = application.map_or(&[][..], |arguments| &arguments[1..]);
            let mut command = Command::new(&executable);
            command.args(arguments);
            if let Some(workers) = options.workers {
                command.env("EXN_WORKER_THREADS", workers.to_string());
            }
            let status = command.status().map_err(|error| {
                build_error(format!("cannot start generated application: {error}"))
            })?;
            let code = status.code().unwrap_or_else(|| signaled_exit_code(&status));
            return Ok(ExitCode::from(code as u8));
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// The exit code a shell reports for a process that ended without one: 128
/// plus the signal on Unix, and 1 elsewhere.
fn signaled_exit_code(status: &std::process::ExitStatus) -> i32 {
    #[cfg(unix)]
    {
        128 + status.signal().unwrap_or(0)
    }
    #[cfg(not(unix))]
    {
        let _ = status;
        1
    }
}

fn revision() -> &'static str {
    option_env!("EXN_BUILD_REVISION").unwrap_or("revision unavailable")
}

fn bundled_path(variable: &str, built_in: Option<&str>) -> Option<OsString> {
    env::var_os(variable).or_else(|| built_in.map(OsString::from))
}

fn parse(args: &[String]) -> Result<Options, Failure> {
    let (command, args) = args
        .split_first()
        .ok_or_else(|| invocation("expected a command, see --help"))?;
    let action = match command.as_str() {
        "check" => Action::Check,
        "build" => Action::Build,
        "run" => Action::Run,
        "emit-rust" => Action::Emit,
        "explain-reachability" => Action::Explain,
        _ => return Err(invocation(format!("unknown command {command}"))),
    };
    if cfg!(target_os = "wasi") && matches!(action, Action::Build | Action::Run) {
        return Err(invocation(
            "use emit-rust in the WASI compiler and link or run on the host",
        ));
    }
    let mut source = None;
    let mut frontend_frame = None;
    let mut entry = None;
    let mut target = None;
    let mut output = None;
    let mut profile = None;
    let mut link_target = None;
    let mut workers = None;
    let mut diagnostics = None;
    let mut archives = Vec::new();
    let mut save = None;
    let mut preference = None;
    let mut remaining = args.iter().map(String::as_str);
    while let Some(argument) = remaining.next() {
        let mut read_value = || {
            remaining
                .next()
                .filter(|value| !value.starts_with("--"))
                .ok_or_else(|| invocation(format!("{argument} requires a value")))
        };
        match argument {
            "--entry" if entry.is_none() => entry = Some(read_value()?),
            "--frontend-frame" if cfg!(target_os = "wasi") && frontend_frame.is_none() => {
                frontend_frame = Some(PathBuf::from(read_value()?));
            }
            "--target" if target.is_none() => target = Some(read_value()?),
            "--native" if target.is_none() => target = Some("native"),
            "--actor" if target.is_none() => target = Some("actor"),
            "--save" | "--persist" | "--save-global" | "--persist-global"
                if save.is_none() && !cfg!(target_os = "wasi") =>
            {
                save = config::command::Destination::of_option(argument);
            }
            "--diagnostics" if diagnostics.is_none() => {
                let format = read_value()?;
                if !matches!(format, "human" | "json") {
                    return Err(invocation("diagnostics must be human or json"));
                }
                diagnostics = Some(format);
            }
            "--out" if action == Action::Build && output.is_none() => {
                output = Some(read_value()?.into())
            }
            "--out-dir" if action == Action::Emit && output.is_none() => {
                output = Some(read_value()?.into())
            }
            "--link-static" if matches!(action, Action::Build | Action::Run) => {
                archives.push(PathBuf::from(read_value()?));
            }
            "--dynamic" if matches!(action, Action::Build | Action::Run) => {
                if link_target.is_some() {
                    return Err(invocation(
                        "--dynamic cannot be combined with --platform or another --dynamic",
                    ));
                }
                link_target = Some(LinkTarget::Dynamic);
            }
            "--platform" if matches!(action, Action::Build | Action::Check) => {
                if link_target.is_some() {
                    return Err(invocation(
                        "--platform cannot be combined with --dynamic or another --platform",
                    ));
                }
                let value = read_value()?;
                let cross = CrossTarget::ALL
                    .into_iter()
                    .find(|target| target.platform() == value)
                    .ok_or_else(|| {
                        invocation(format!("unsupported application platform {value:?}"))
                    })?;
                link_target = Some(LinkTarget::Cross(cross));
            }
            "--workers" if matches!(action, Action::Build | Action::Run) && workers.is_none() => {
                workers = Some(
                    read_value()?
                        .parse::<NonZeroUsize>()
                        .map_err(|_| invocation("--workers requires a positive integer"))?,
                );
            }
            "--prefer-safe" | "--prefer-unsafe" | "--prefer-default"
                if matches!(action, Action::Build | Action::Run | Action::Emit)
                    && preference.is_none() =>
            {
                preference = Some(match argument {
                    "--prefer-safe" => runtime_alternatives::Preference::Safe,
                    "--prefer-unsafe" => runtime_alternatives::Preference::Unsafe,
                    _ => runtime_alternatives::Preference::Default,
                });
            }
            "--release" | "--debug" | "--small" | "--fast"
                if matches!(action, Action::Build | Action::Run) && profile.is_none() =>
            {
                profile = Some(match argument {
                    "--release" => ApplicationProfile::Release,
                    "--small" => ApplicationProfile::Small,
                    "--fast" => ApplicationProfile::Fast,
                    _ => ApplicationProfile::Debug,
                });
            }
            value if !value.starts_with('-') && source.is_none() => {
                source = Some(PathBuf::from(value))
            }
            _ => {
                return Err(invocation(format!(
                    "unexpected or repeated argument {argument}"
                )));
            }
        }
    }
    let source = source.ok_or_else(|| invocation("expected an Elixir source file"))?;
    let (target, saved) = resolve_target(target, save, &source)?;
    if cfg!(target_os = "wasi") {
        if frontend_frame.is_none() {
            return Err(invocation(
                "the WASI compiler requires --frontend-frame FILE",
            ));
        }
        if target != Target::Native {
            return Err(invocation("the WASI compiler requires --native"));
        }
    }
    if target != Target::Actor && workers.is_some() {
        return Err(invocation("--workers requires the actor target"));
    }
    let entry = entry.map(parse_entry).transpose()?;
    let profile = profile.unwrap_or_default();
    let link_target = link_target.unwrap_or_default();
    if matches!(
        profile,
        ApplicationProfile::Small | ApplicationProfile::Fast
    ) {
        let restricted = match link_target {
            LinkTarget::Host => None,
            LinkTarget::Dynamic => Some("--dynamic"),
            LinkTarget::Cross(target) => Some(target.platform()),
        };
        if let Some(restricted) = restricted {
            return Err(invocation(format!(
                "{restricted} requires the release or debug profile"
            )));
        }
    }
    if let LinkTarget::Cross(cross) = link_target
        && (target != Target::Native || !archives.is_empty())
    {
        return Err(invocation(format!(
            "{} requires --native and does not accept --link-static",
            cross.platform()
        )));
    }
    Ok(Options {
        action,
        target,
        entry,
        source,
        frontend_frame,
        output,
        profile,
        link_target,
        workers,
        archives,
        saved,
        preference: runtime_alternatives::resolve_from_environment(preference)
            .map_err(invocation)?,
    })
}

/// The target from the first layer that sets it (decision 0009), after
/// saving a target given on the command line when asked to.
fn resolve_target(
    argument: Option<&str>,
    save: Option<config::command::Destination>,
    source: &Path,
) -> Result<(Target, Option<String>), Failure> {
    let argument = argument
        .map(|value| config::Key::Target.parse(value, "--target"))
        .transpose()
        .map_err(invocation)?;
    let mut saved = None;
    let value = if cfg!(target_os = "wasi") {
        argument
    } else {
        let variable = |name: &str| env::var_os(name);
        let project = config::project_directory(source);
        if let Some(destination) = save {
            let settings: Vec<_> = argument
                .map(|value| (config::Key::Target, value))
                .into_iter()
                .collect();
            let path = config::command::save(destination, &project, &settings, &variable)
                .map_err(configuration)?;
            saved = Some(config::command::describe_saved(&settings, &path));
        }
        let layers = config::Config::load(&project, &variable).map_err(configuration)?;
        layers
            .resolve(config::Key::Target, argument)
            .map(|resolved| resolved.value)
    };
    let target = match value {
        Some("native") => Target::Native,
        Some("actor") => Target::Actor,
        _ => {
            return Err(invocation(
                "choose --native or --actor, set EXN_TARGET, or save a target with --save; see exn config",
            ));
        }
    };
    Ok((target, saved))
}

fn parse_entry(value: &str) -> Result<FunctionId, Failure> {
    let (qualified, arity) = value
        .rsplit_once('/')
        .ok_or_else(|| invocation("expected --entry Module.function/0"))?;
    let (module, name) = qualified
        .rsplit_once('.')
        .ok_or_else(|| invocation("expected --entry Module.function/0"))?;
    let module = module.strip_prefix("Elixir.").unwrap_or(module);
    if module.is_empty() || name.is_empty() || arity != "0" {
        return Err(invocation(
            "entry must name a public zero-arity function, such as Hello.main/0",
        ));
    }
    Ok(FunctionId::new(module, name, 0))
}

fn select_entry(
    explicit: Option<FunctionId>,
    script: Option<wire::ScriptEntry>,
    definitions: &[wire::Function],
    source: &Path,
) -> Result<FunctionId, Failure> {
    if let Some(entry) = explicit {
        return Ok(entry);
    }
    if let Some(entry) = script {
        return Ok(FunctionId::new(&entry.module, &entry.name, 0));
    }
    let candidates: Vec<_> = definitions
        .iter()
        .filter(|function| {
            function.public
                && function.name == "main"
                && function.arity == 0
                && Path::new(
                    function
                        .entry_source
                        .as_deref()
                        .unwrap_or(&function.span.file),
                ) == source
        })
        .map(|function| FunctionId::new(&function.module, &function.name, 0))
        .collect();
    match candidates.as_slice() {
        [entry] => Ok(entry.clone()),
        [] => Err((
            1,
            Diagnostic::error(
                "EXN-ENTRY",
                "no public main/0 found, pass --entry Module.function/0",
            ),
        )),
        candidates => Err((
            1,
            Diagnostic::error(
                "EXN-ENTRY",
                format!(
                    "multiple public entries, choose with --entry ({})",
                    candidates
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ),
        )),
    }
}

/// Definitions, an inferred script entry, and Mix project data.
type Captured = (
    Vec<wire::Function>,
    Option<wire::ScriptEntry>,
    wire::Project,
);

fn capture(
    source: &Path,
    supplied_frame: Option<&Path>,
    sdk: Option<&toolchain::Toolchain>,
    entry: Option<&FunctionId>,
    target: Target,
    json: bool,
) -> Result<Captured, Failure> {
    fs::metadata(source)
        .and_then(|metadata| {
            if metadata.is_file() || (metadata.is_dir() && source.join("mix.exs").is_file()) {
                Ok(())
            } else {
                Err(io::Error::other(
                    "expected an ordinary file or a Mix project directory",
                ))
            }
        })
        .map_err(|error| build_error(format!("cannot read {}: {error}", source.display())))?;
    if let Some(frame) = supplied_frame {
        return read_frame(frame, source, json);
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "native only: the WASI compiler requires a frontend frame and returns above"
    )]
    let scratch = tempfile::tempdir().map_err(internal)?;
    let frame = scratch.path().join("frontend.frame");
    let (frontend, elixir, erlang) = frontend_paths(sdk)?;
    let mut command = elixir_command(&elixir, erlang)?;
    let report = env::var_os(work_report::REPORT);
    let frontend_work = work_report::frontend_file(report.as_deref(), scratch.path());
    if let Some(path) = &frontend_work {
        command.env(work_report::FRONTEND_WORK, path);
    }
    let compiler = env::current_exe().map_err(internal)?;
    // The frontend parses with this compiler's parser (`exn parsed`), or
    // with the program EXN_PARSER names when it is set: a compiler run under
    // an emulator needs one that runs it the same way.
    let parser = env::var_os("EXN_PARSER").unwrap_or_else(|| compiler.clone().into_os_string());
    command.env("EXN_PARSER", parser);
    command.env("EXN_ADAPTER_QUERY", compiler);
    command.env(
        "EXN_ADAPTER_TARGET",
        if target == Target::Native {
            "native"
        } else {
            "actor"
        },
    );
    let result = command
        .arg("-r")
        .arg(frontend.join("capture.exs"))
        .arg("-r")
        .arg(frontend.join("bindings.exs"))
        .arg("-r")
        .arg(frontend.join("closures.exs"))
        .arg("-r")
        .arg(frontend.join("enumerable_delegates.exs"))
        .arg("-r")
        .arg(frontend.join("exchange.exs"))
        .arg(frontend.join("main.exs"))
        .arg(source)
        .arg(&frame)
        .args(entry.map(ToString::to_string))
        .output()
        .map_err(internal)?;
    for (level, output) in [("stdout", result.stdout), ("stderr", result.stderr)] {
        if !output.is_empty() {
            let mut diagnostic = Diagnostic::error(
                "EXN-FRONTEND-OUTPUT",
                format!("{level}: {}", String::from_utf8_lossy(&output).trim_end()),
            );
            diagnostic.severity = "info".into();
            diagnostic.print(json);
        }
    }
    if !result.status.success() {
        return Err((
            70,
            Diagnostic::error(
                "EXN-FRONTEND",
                format!("Elixir frontend exited with {}", result.status),
            ),
        ));
    }
    if let (Some(report), Some(path)) = (report, frontend_work) {
        work_report::append_frontend(Path::new(&report), &path).map_err(internal)?;
    }
    read_frame(&frame, source, json)
}

/// The frontend's directory, the pinned Elixir and the directory of its
/// Erlang's programs: the SDK's, or those the compiler was built with.
fn frontend_paths(
    sdk: Option<&toolchain::Toolchain>,
) -> Result<(PathBuf, PathBuf, Option<PathBuf>), Failure> {
    if let Some(sdk) = sdk {
        let (frontend, elixir, erlang) = sdk.frontend()?;
        return Ok((frontend, elixir, Some(erlang)));
    }
    let frontend = bundled_path("EXN_FRONTEND", option_env!("EXN_FRONTEND")).ok_or_else(|| {
        invocation("cannot locate the ExNative toolchain or development frontend")
    })?;
    let elixir = bundled_path("EXN_ELIXIR", option_env!("EXN_ELIXIR"))
        .ok_or_else(|| invocation("cannot locate pinned Elixir"))?;
    Ok((
        frontend.into(),
        elixir.into(),
        option_env!("EXN_ERLANG_BIN").map(PathBuf::from),
    ))
}

/// `elixir` started as the frontend is: its schedulers quiet
/// (frontend_vm.rs) and its Erlang first on the PATH.
fn elixir_command(elixir: &Path, erlang: Option<PathBuf>) -> Result<Command, Failure> {
    let mut command = frontend_vm::command(elixir, env::var_os("ERL_AFLAGS"));
    if let Some(erlang) = erlang {
        let ambient = env::var_os("PATH");
        let paths = std::iter::once(erlang).chain(ambient.iter().flat_map(env::split_paths));
        command.env("PATH", env::join_paths(paths).map_err(internal)?);
    }
    Ok(command)
}

/// The command that starts the compiler's pinned Elixir, for `exn parse
/// --compare`: the one its frontend runs.
fn pinned_elixir() -> Result<Command, Failure> {
    if cfg!(target_os = "wasi") {
        return Err(invocation("the WASI compiler cannot run Elixir"));
    }
    let sdk = toolchain::Toolchain::discover()
        .map_err(|error| invocation(format!("cannot load the ExNative toolchain: {error}")))?;
    let (_, elixir, erlang) = frontend_paths(sdk.as_ref())?;
    elixir_command(&elixir, erlang)
}

fn read_frame(frame: &Path, source: &Path, json: bool) -> Result<Captured, Failure> {
    let packet = wire::decode(fs::File::open(frame).map_err(internal)?).map_err(internal)?;
    match packet {
        wire::Packet::Ok(packet) => {
            let wire::OkPacket {
                functions,
                diagnostics,
                script_entry,
                applications,
                application_specs,
                application_env,
                runtime_config,
                runtime_config_error,
                runtime_loader,
                static_atoms,
                available_modules,
            } = *packet;
            for diagnostic in diagnostics {
                diagnostic.source_excerpt(source, json).print(json);
            }
            let project = wire::Project {
                applications,
                application_specs,
                application_env,
                runtime_config,
                runtime_config_error,
                runtime_loader,
                static_atoms,
                available_modules,
            };
            Ok((functions, script_entry.map(|entry| *entry), project))
        }
        wire::Packet::SourceError { mut diagnostics } => {
            let last = diagnostics
                .pop()
                .ok_or_else(|| internal("frontend rejected source without diagnostics"))?;
            for diagnostic in diagnostics {
                diagnostic.source_excerpt(source, json).print(json);
            }
            Err((1, last))
        }
    }
}

/// The directory of the core_math_rs sources that a program calling a
/// transcendental `:math` function builds: the SDK's, else
/// `EXN_CORE_MATH_SOURCE`, else the one the packaged compiler was built
/// with. The compiler does not carry them, so that a new core_math_rs pin
/// changes only the programs that use it
/// (docs/decisions/0014-correctly-rounded-math.md).
fn core_math_source(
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

fn build(
    program: &analysis::Program,
    path: &Path,
    options: toolchain::BuildOptions<'_>,
    sdk: Option<&toolchain::Toolchain>,
    json: bool,
    preference: runtime_alternatives::Preference,
) -> Result<(), Failure> {
    let toolchain::BuildOptions {
        profile,
        link_target,
        workers,
        archives,
    } = options;
    let dynamic = link_target == LinkTarget::Dynamic;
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
                .contains_key("enum-map-join"));
    let core_math = core_math_source(program, sdk)?;
    emit::package(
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
        return sdk.build(program, scratch, path, parent, options, json);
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
    Ok(())
}

fn static_archive(path: &Path, output: &Path) -> Result<String, Failure> {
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

fn invocation(message: impl Into<String>) -> Failure {
    (2, Diagnostic::error("EXN-INVOCATION", message))
}

fn configuration(message: impl Into<String>) -> Failure {
    (2, Diagnostic::error("EXN-CONFIG", message))
}

fn internal(error: impl std::fmt::Display) -> Failure {
    (70, Diagnostic::error("EXN-INTERNAL", error.to_string()))
}

fn build_error(message: impl Into<String>) -> Failure {
    (1, Diagnostic::error("EXN-BUILD", message))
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
