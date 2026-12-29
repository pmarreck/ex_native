//! The command line: its help text, the actions and the options of the
//! commands that compile a program, and how they are read and resolved.

use crate::analysis::{FunctionId, Target};
use crate::{Failure, config, configuration, invocation, runtime_alternatives};
use std::env;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

pub(crate) const HELP: &str = "ExNative compiles a static subset of Elixir through Rust.

Usage:
  exn check SOURCE [--native|--actor] [--entry Module.function/0]
  exn build SOURCE [--native|--actor] [--entry Module.function/0] [--release|--small|--fast] [--workers N] [--prefer-safe|--prefer-unsafe|--prefer-default] [--out FILE] [--print-reachability]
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
  --print-reachability      Print the generated reachability JSON after a successful build
  --warnings-as-errors      Fail on project warnings
  --dependency-warnings-as-errors
                            Fail on dependency warnings
  --release, --debug        Application build profile (default debug)
  --small                  Release profile with a smaller Rust standard library
  --fast                   Optimize for speed and use mimalloc
  --workers N              Worker threads for actor build (default) or run (override)
  --link-static FILE       Link a static archive for reached C declarations
  --dynamic               Enable the glibc shared-library loader for build or run
  --platform PLATFORM     Build, check or emit for wasm32-wasip1, mswin-amd64, or mswin-arm64
  --help, --about           Usage and build identity

Actor worker settings can also be set with EXN_WORKER_THREADS.

Settings come from the first of: the command line; the environment
(EXN_TARGET=native|actor); the project's exnative.json, beside mix.exs or
beside a single source file; the global config.json in EXN_CONFIG_DIR,
else $XDG_CONFIG_HOME/exnative or ~/.config/exnative (%APPDATA%\\exnative on
Windows). There is no default target. exn config shows each setting, where
it came from, and where the files live.";

pub(crate) const WASI_HELP: &str = "ExNative compiler for a WASI Preview 1 host.

Usage:
  exn check SOURCE --native
  exn emit-rust SOURCE --native --out-dir DIRECTORY
  exn explain-reachability SOURCE --native
  exn version [--verbose]

Give the WASI module access to the source and output directory. The compiler
expands source directly in Rust. The host links and runs applications.
Use --entry to choose an entry point explicitly,
--diagnostics json for JSON diagnostics, --warnings-as-errors to fail on
project warnings and --dependency-warnings-as-errors for dependencies.";

/// The usage lines of one command, taken from the help text so that they
/// cannot fall out of step with it, or None for a name the help text does
/// not list.
pub(crate) fn command_usage(command: &str) -> Option<String> {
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Check,
    Build,
    Run,
    Emit,
    Explain,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum ApplicationProfile {
    #[default]
    Debug,
    Release,
    Small,
    Fast,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum LinkTarget {
    #[default]
    Host,
    Dynamic,
    Cross(CrossTarget),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CrossTarget {
    Wasi,
    WindowsAmd64,
    WindowsArm64,
}

impl CrossTarget {
    pub(crate) const ALL: [Self; 3] = [Self::Wasi, Self::WindowsAmd64, Self::WindowsArm64];

    pub(crate) fn platform(self) -> &'static str {
        match self {
            Self::Wasi => "wasm32-wasip1",
            Self::WindowsAmd64 => "mswin-amd64",
            Self::WindowsArm64 => "mswin-arm64",
        }
    }

    pub(crate) fn extension(self) -> &'static str {
        match self {
            Self::Wasi => ".wasm",
            Self::WindowsAmd64 | Self::WindowsArm64 => ".exe",
        }
    }
}

pub(crate) struct Options {
    pub(crate) action: Action,
    pub(crate) target: Target,
    pub(crate) source: PathBuf,
    pub(crate) frontend_frame: Option<PathBuf>,
    pub(crate) entry: Option<FunctionId>,
    pub(crate) output: Option<PathBuf>,
    pub(crate) print_reachability: bool,
    pub(crate) profile: ApplicationProfile,
    pub(crate) link_target: LinkTarget,
    pub(crate) workers: Option<NonZeroUsize>,
    pub(crate) archives: Vec<PathBuf>,
    /// What --save or --save-global wrote, for the build's report.
    pub(crate) saved: Option<String>,
    pub(crate) preference: runtime_alternatives::Preference,
    /// Whether a compile-time warning fails the command, as in Elixir.
    pub(crate) warnings_as_errors: bool,
    pub(crate) dependency_warnings_as_errors: bool,
}

pub(crate) fn parse(args: &[String]) -> Result<Options, Failure> {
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
    let mut print_reachability = false;
    let mut profile = None;
    let mut link_target = None;
    let mut workers = None;
    let mut diagnostics = None;
    let mut archives = Vec::new();
    let mut save = None;
    let mut preference = None;
    let mut warnings_as_errors = false;
    let mut dependency_warnings_as_errors = false;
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
            "--warnings-as-errors" if !warnings_as_errors => warnings_as_errors = true,
            "--dependency-warnings-as-errors" if !dependency_warnings_as_errors => {
                dependency_warnings_as_errors = true;
            }
            "--diagnostics" if diagnostics.is_none() => {
                let format = read_value()?;
                if !matches!(format, "human" | "json") {
                    return Err(invocation("diagnostics must be human or json"));
                }
                diagnostics = Some(format);
            }
            "--print-reachability" if action == Action::Build && !print_reachability => {
                print_reachability = true;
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
            "--platform" if matches!(action, Action::Build | Action::Check | Action::Emit) => {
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
        if !cfg!(feature = "independent") && frontend_frame.is_none() {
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
        print_reachability,
        profile,
        link_target,
        workers,
        archives,
        saved,
        preference: runtime_alternatives::resolve_from_environment(preference)
            .map_err(invocation)?,
        warnings_as_errors,
        dependency_warnings_as_errors,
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
