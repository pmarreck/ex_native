//! Capture analyzer input from source or a frontend frame and select the entry.

use crate::analysis::{FunctionId, Target};
use crate::diagnostic::Diagnostic;
#[cfg(feature = "independent")]
use crate::direct;
use crate::{
    Failure, build_error, bundled_path, frontend_vm, internal, invocation, toolchain, wire,
    work_report,
};
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(crate) fn select_entry(
    explicit: Option<FunctionId>,
    script: Option<&wire::ScriptEntry>,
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

/// The program's functions, script entry and project, and how many warnings
/// the frontend reported, which --warnings-as-errors counts.
pub(crate) struct Captured {
    pub definitions: Vec<wire::Function>,
    pub script_entry: Option<wire::ScriptEntry>,
    pub project: wire::Project,
    pub frontend_warnings: usize,
    pub dependency_warnings: usize,
    #[cfg(feature = "independent")]
    pub references: Vec<direct::References>,
}

pub(crate) fn capture(
    source: &Path,
    supplied_frame: Option<&Path>,
    sdk: Option<&toolchain::Toolchain>,
    entry: Option<&FunctionId>,
    target: Target,
    json: bool,
    #[cfg(feature = "independent")] mut warn: impl FnMut(Diagnostic),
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
    #[cfg(feature = "independent")]
    if supplied_frame.is_none() {
        let direct::Compilation {
            project,
            script_entry,
            functions,
            references,
            warnings,
        } = direct::compile(source, target == Target::Actor).map_err(|failure| (1, failure.0))?;
        let mut frontend_warnings = 0;
        let mut dependency_warnings = 0;
        for diagnostic in warnings {
            if diagnostic.severity == "warning" {
                if diagnostic
                    .span
                    .as_ref()
                    .is_some_and(|s| project.dependency_sources.contains(&s.file))
                {
                    dependency_warnings += 1;
                } else {
                    frontend_warnings += 1;
                }
            }
            warn(diagnostic.source_excerpt(source, json));
        }
        return Ok(Captured {
            definitions: functions,
            script_entry,
            project,
            frontend_warnings,
            dependency_warnings,
            references,
        });
    }
    if let Some(frame) = supplied_frame {
        return read_frame(frame, source, json);
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "only legacy host compilation needs a scratch directory"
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

/// Resolve an external oracle only when the user requests a comparison.
pub(crate) fn comparison_elixir() -> Result<Command, Failure> {
    if cfg!(target_os = "wasi") {
        return Err(invocation("the WASI compiler cannot run Elixir"));
    }
    if cfg!(feature = "independent") {
        // Only an explicit parser comparison runs an external oracle.
        let path = std::env::var_os("EXN_ELIXIR").unwrap_or_else(|| "elixir".into());
        return elixir_command(Path::new(&path), None);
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
                frontend_directory,
            } = *packet;
            let warnings = diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.severity == "warning")
                .count();
            for diagnostic in diagnostics {
                diagnostic.source_excerpt(source, json).print(json);
            }
            let project = wire::Project {
                dependency_sources: Default::default(),
                #[cfg(feature = "independent")]
                source_modules: Default::default(),
                #[cfg(feature = "independent")]
                tuple_sites: Default::default(),
                #[cfg(feature = "independent")]
                runtime_writes: Default::default(),
                #[cfg(feature = "independent")]
                mutable_settings: None,
                #[cfg(feature = "independent")]
                runtime_settings: None,
                #[cfg(feature = "independent")]
                standalone: false,
                #[cfg(feature = "independent")]
                release_apps: None,
                on_load: vec![],
                applications,
                application_specs,
                application_env,
                runtime_config,
                runtime_config_error,
                runtime_loader,
                static_atoms,
                available_modules,
                frontend_directory,
            };
            Ok(Captured {
                definitions: functions,
                script_entry: script_entry.map(|entry| *entry),
                project,
                frontend_warnings: warnings,
                dependency_warnings: 0,
                #[cfg(feature = "independent")]
                references: Vec::new(),
            })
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
