mod analysis;
mod capture;
mod command_line;
mod compare;
mod compiler_stack;
mod config;
mod contracts;
mod diagnostic;
#[cfg(feature = "independent")]
mod direct;
mod emit;
mod explicit_else;
mod ffi;
mod frontend_vm;
// A runtime template compiled into the compiler for its shared types;
// generated programs use the parts the compiler does not.
#[cfg(test)]
#[expect(
    dead_code,
    reason = "runtime template: generated programs use what the compiler's tests do not"
)]
mod binary_runtime;
#[expect(
    dead_code,
    reason = "runtime template: generated programs use what the compiler does not"
)]
mod inspect_modes;
#[path = "runtime/int_checked.rs"]
mod int_checked;
#[path = "runtime/int_digits.rs"]
mod int_digits;
#[cfg(test)]
mod map_key_runtime;
mod map_order;
#[cfg(test)]
mod map_runtime;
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
#[cfg(feature = "entry-checks")]
mod entries;
mod numeric;
mod parse_command;
mod parsed;
mod prepare;
mod program_build;
mod runtime_alternatives;
mod shapes;
#[cfg(test)]
mod test_support;
mod toolchain;
mod type_predicate;
#[cfg(test)]
#[path = "runtime/map_hashed.rs"]
#[expect(
    dead_code,
    reason = "generated programs use the template's whole interface; the compiler only tests it"
)]
mod typed_map_hashed;
mod unicode_normalization;
mod wire;
mod work_report;

use analysis::Target;
use capture::{capture, comparison_elixir, select_entry};
use command_line::{Action, ApplicationProfile, HELP, LinkTarget, WASI_HELP, command_usage, parse};
use compiler_stack::with_compiler_stack;
use diagnostic::Diagnostic;
use program_build::{build, core_math_source};
#[cfg(test)]
use std::cell::OnceCell as ExnOnceCell;
use std::env;
use std::ffi::OsString;
use std::fs;
#[cfg(unix)]
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
#[cfg(test)]
use std::rc::Rc as ExnShared;

type Failure = (u8, Diagnostic);

const ELIXIR_VERSION: &str = "1.20.5";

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
        #[cfg(feature = "entry-checks")]
        ["analyze-entries", ..] => return entries::run(&args[1..]),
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
            return Ok(parse_command::run(&args[1..], comparison_elixir));
        }
        ["version"] | ["version", "--verbose"] => {
            println!("exnative {} ({})", env!("CARGO_PKG_VERSION"), revision());
            if args.len() == 2 {
                let target = option_env!("EXN_BUILD_TARGET").unwrap_or("unpackaged");
                println!(
                    "Elixir {ELIXIR_VERSION} / OTP 28.5.0.8\nFrontend protocol 1\nAdapter registry 1\nRust nightly-2026-11-15 / {target}"
                );
            }
            return Ok(ExitCode::SUCCESS);
        }
        _ => {}
    }

    let mut options = parse(args)?;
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
    let mut captured = capture(
        &options.source,
        options.frontend_frame.as_deref(),
        sdk.as_ref(),
        options.entry.as_ref(),
        options.target,
        json,
        #[cfg(feature = "independent")]
        |warning| warning.print(json),
    )
    .map_err(|(status, error)| (status, error.source_excerpt(&options.source, json)))?;
    let program = prepare::analyze(&mut captured, &mut options, sdk.as_ref(), json, |warning| {
        warning.print(json)
    })?;
    #[cfg(feature = "independent")]
    let references = captured.references;
    match options.action {
        Action::Check => {}
        Action::Explain => {
            #[cfg(feature = "independent")]
            // Explicit legacy frames carry no source-role table. Preserve their
            // original report format, including field order.
            let report = if options.frontend_frame.is_some() {
                serde_json::to_string_pretty(&program.reachability)
            } else {
                direct::explain(&program, &references)
                    .and_then(|value| serde_json::to_string_pretty(&value))
            }
            .map_err(internal)?;
            #[cfg(not(feature = "independent"))]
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
            #[cfg(feature = "independent")]
            if options.frontend_frame.is_none() {
                let file = path.join("source-aliases.json");
                let aliases = direct::source_aliases(&program, &references);
                let table = serde_json::to_vec_pretty(&aliases).map_err(internal)?;
                fs::write(&file, table).map_err(|error| {
                    build_error(format!("cannot write {}: {error}", file.display()))
                })?;
            }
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
            let report = build(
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
            if options.print_reachability {
                use std::io::Write;
                let mut output = std::io::stdout().lock();
                output
                    .write_all(&report)
                    .and_then(|()| writeln!(output))
                    .map_err(|error| {
                        build_error(format!(
                            "built {}, but could not print its reachability report: {error}",
                            path.display()
                        ))
                    })?;
            }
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
