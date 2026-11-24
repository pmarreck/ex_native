mod analysis;
mod diagnostic;
mod emit;
mod wire;

use analysis::FunctionId;
use diagnostic::Diagnostic;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const HELP: &str = "ExNative compiles a static subset of Elixir through Rust.

Usage:
  exnative check SOURCE --entry Module.function/0 --target native
  exnative build SOURCE --entry Module.function/0 --target native [--release] [--out FILE]
  exnative emit-rust SOURCE --entry Module.function/0 --target native --out-dir DIRECTORY
  exnative explain-reachability SOURCE --entry Module.function/0 --target native
  exnative version [--verbose]

Options:
  --diagnostics human|json   Diagnostic format (default human)
  --release, --debug        Application build profile (default debug)
  --help, --about           Usage and build identity";

type Failure = (u8, Diagnostic);

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let json = args
        .windows(2)
        .any(|pair| pair[0] == "--diagnostics" && pair[1] == "json");
    let args = args
        .into_iter()
        .map(|arg| arg.into_string())
        .collect::<Result<Vec<_>, _>>();
    let outcome = match args {
        Ok(args) => run(&args, json),
        Err(_) => Err(invocation("expected UTF-8 command arguments")),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err((status, diagnostic)) => {
            diagnostic.print(json);
            status.into()
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Check,
    Build,
    Emit,
    Explain,
}

struct Options {
    action: Action,
    source: PathBuf,
    entry: FunctionId,
    output: Option<PathBuf>,
    release: bool,
}

fn run(args: &[String], json: bool) -> Result<(), Failure> {
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["--help"] | ["-h"] => {
            println!("{HELP}");
            return Ok(());
        }
        ["--about"] => {
            println!(
                "exnative {} ({}) | Elixir to native executables | PF=linux-amd64 VARIANT=musl",
                env!("CARGO_PKG_VERSION"),
                revision()
            );
            return Ok(());
        }
        ["version"] | ["version", "--verbose"] => {
            println!("exnative {} ({})", env!("CARGO_PKG_VERSION"), revision());
            if args.len() == 2 {
                println!(
                    "Elixir 1.20.5 / OTP 28.5.0.8\nFrontend protocol 1\nAdapter registry 1\nRust nightly-2026-11-15 / x86_64-unknown-linux-musl"
                );
            }
            return Ok(());
        }
        _ => {}
    }

    let options = parse(args)?;
    let definitions = capture(&options.source, json)?;
    let program = analysis::analyze(&definitions, options.entry)
        .map_err(|error| (if error.code == "EXN-INTERNAL" { 70 } else { 1 }, error))?;
    match options.action {
        Action::Check => Ok(()),
        Action::Explain => {
            let report = serde_json::to_string_pretty(&program.reachability).map_err(internal)?;
            println!("{report}");
            Ok(())
        }
        Action::Emit => {
            let path = options
                .output
                .ok_or_else(|| invocation("emit-rust requires --out-dir"))?;
            fs::create_dir(&path).map_err(|error| {
                build_error(format!("cannot create {}: {error}", path.display()))
            })?;
            emit::package(&program, &path)
                .map_err(|error| build_error(format!("cannot emit {}: {error}", path.display())))
        }
        Action::Build => {
            let path = match options.output {
                Some(path) => path,
                None => PathBuf::from(
                    options
                        .source
                        .file_stem()
                        .ok_or_else(|| invocation("cannot derive executable name from source"))?,
                ),
            };
            build(&program, &path, options.release, json)
        }
    }
}

fn revision() -> &'static str {
    option_env!("EXN_BUILD_REVISION").unwrap_or("revision unavailable")
}

fn parse(args: &[String]) -> Result<Options, Failure> {
    let (command, args) = args
        .split_first()
        .ok_or_else(|| invocation("expected a command, see --help"))?;
    let action = match command.as_str() {
        "check" => Action::Check,
        "build" => Action::Build,
        "emit-rust" => Action::Emit,
        "explain-reachability" => Action::Explain,
        _ => return Err(invocation(format!("unknown command {command}"))),
    };
    let mut source = None;
    let mut entry = None;
    let mut target = None;
    let mut output = None;
    let mut release = None;
    let mut diagnostics = None;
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
            "--target" if target.is_none() => target = Some(read_value()?),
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
            "--release" | "--debug" if action == Action::Build && release.is_none() => {
                release = Some(argument == "--release")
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
    match target {
        Some("native") => {}
        Some("actor") => {
            return Err((
                2,
                Diagnostic::error(
                    "EXN-TARGET-UNAVAILABLE",
                    "the actor target is scheduled for M8",
                ),
            ));
        }
        _ => return Err(invocation("expected --target native")),
    }
    let entry =
        parse_entry(entry.ok_or_else(|| invocation("expected --entry Module.function/0"))?)?;
    let source = source.ok_or_else(|| invocation("expected an Elixir source file"))?;
    Ok(Options {
        action,
        entry,
        source,
        output,
        release: release.unwrap_or(false),
    })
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

fn capture(source: &Path, json: bool) -> Result<Vec<wire::Function>, Failure> {
    fs::metadata(source)
        .and_then(|metadata| {
            if metadata.is_file() {
                Ok(())
            } else {
                Err(io::Error::other("expected an ordinary file"))
            }
        })
        .map_err(|error| build_error(format!("cannot read {}: {error}", source.display())))?;
    let scratch = tempfile::tempdir().map_err(internal)?;
    let frame = scratch.path().join("frontend.frame");
    let frontend = env::var_os("EXN_FRONTEND")
        .ok_or_else(|| invocation("use the Nix-packaged compiler to locate its frontend"))?;
    let elixir = env::var_os("EXN_ELIXIR")
        .ok_or_else(|| invocation("use the Nix-packaged compiler to locate pinned Elixir"))?;
    let frontend = PathBuf::from(frontend);
    let result = Command::new(elixir)
        .arg("-r")
        .arg(frontend.join("capture.exs"))
        .arg("-r")
        .arg(frontend.join("exchange.exs"))
        .arg(frontend.join("main.exs"))
        .arg(source)
        .arg(&frame)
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
    let packet = wire::decode(fs::File::open(frame).map_err(internal)?).map_err(internal)?;
    match packet {
        wire::Packet::Ok {
            functions,
            diagnostics,
        } => {
            for diagnostic in diagnostics {
                diagnostic.print(json);
            }
            Ok(functions)
        }
        wire::Packet::SourceError { mut diagnostics } => {
            let last = diagnostics
                .pop()
                .ok_or_else(|| internal("frontend rejected source without diagnostics"))?;
            for diagnostic in diagnostics {
                diagnostic.print(json);
            }
            Err((1, last))
        }
    }
}

fn build(
    program: &analysis::Program,
    path: &Path,
    release: bool,
    json: bool,
) -> Result<(), Failure> {
    let parent = path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let output_directory = fs::File::open(parent)
        .map_err(|error| build_error(format!("cannot open {}: {error}", parent.display())))?;
    output_directory
        .lock()
        .map_err(|error| build_error(format!("cannot lock {}: {error}", parent.display())))?;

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
    let builder = env::var_os("EXN_APP_BUILDER").ok_or_else(|| {
        invocation("use the Nix-packaged compiler to locate the application builder")
    })?;
    let scratch = tempfile::tempdir().map_err(internal)?;
    emit::package(program, scratch.path()).map_err(internal)?;
    let mut command = Command::new("nix");
    command
        .args(["build", "--file"])
        .arg(builder)
        .args(["--argstr", "srcDir"])
        .arg(scratch.path())
        .args([
            "--arg",
            "release",
            if release { "true" } else { "false" },
            "--out-link",
        ])
        .arg(path);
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

fn invocation(message: impl Into<String>) -> Failure {
    (2, Diagnostic::error("EXN-INVOCATION", message))
}

fn internal(error: impl std::fmt::Display) -> Failure {
    (70, Diagnostic::error("EXN-INTERNAL", error.to_string()))
}

fn build_error(message: impl Into<String>) -> Failure {
    (1, Diagnostic::error("EXN-BUILD", message))
}
