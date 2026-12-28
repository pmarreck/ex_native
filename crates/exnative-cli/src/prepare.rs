//! All commands check entry-specific reachability, diagnostics and target
//! constraints here. Only the source capture is reusable across entries.
use crate::command_line::{Action, ApplicationProfile, CrossTarget, LinkTarget, Options};
use crate::{Diagnostic, Failure, analysis, capture, diagnostic, select_entry, toolchain};
#[cfg(feature = "independent")]
use crate::{direct, internal};
use std::path::Path;

pub(crate) fn analyze(
    captured: &mut capture::Captured,
    options: &mut Options,
    sdk: Option<&toolchain::Toolchain>,
    json: bool,
    mut warn: impl FnMut(Diagnostic),
) -> Result<analysis::Program, Failure> {
    let definitions = &captured.definitions;
    let project = &mut captured.project;
    let entry = select_entry(
        options.entry.take(),
        captured.script_entry.as_ref(),
        definitions,
        &options.source,
    )?;
    #[cfg(feature = "independent")]
    let result = project.analyze_configured(definitions, entry, options.target);
    #[cfg(not(feature = "independent"))]
    let result = analysis::analyze(definitions, project, entry, options.target);
    let mut program = result.map_err(|error| {
        let status = if error.code == "EXN-INTERNAL" { 70 } else { 1 };
        (status, error.source_excerpt(&options.source, json))
    })?;
    program
        .verify_configuration_receivers(project, definitions)
        .map_err(|error| (1, error.source_excerpt(&options.source, json)))?;
    // Explicit frame comparisons use the same analyzer and report their own provenance.
    #[cfg(feature = "independent")]
    if options.frontend_frame.is_none() {
        direct::verify_independent(&program.reachability).map_err(internal)?;
    }
    // Warnings about the program's own source, after the frontend's; captured
    // library code is compiled without them, as Elixir's precompiled library is.
    let mut warnings = captured.frontend_warnings;
    let mut dependency_warnings = captured.dependency_warnings;
    let dependencies = &project.dependency_sources;
    for warning in analysis::arithmetic_warnings(&program) {
        if warning
            .span
            .as_ref()
            .is_some_and(|s| dependencies.contains(&s.file))
        {
            warn(warning.source_excerpt(&options.source, json));
            dependency_warnings += 1;
        } else if warning
            .span
            .as_ref()
            .is_some_and(|span| diagnostic::in_source(&options.source, span))
        {
            warn(warning.source_excerpt(&options.source, json));
            warnings += 1;
        }
    }
    if options.warnings_as_errors && warnings > 0 {
        let plural = if warnings == 1 { "" } else { "s" };
        return Err((
            1,
            Diagnostic::error(
                "EXN-WARNINGS",
                format!(
                    "compilation failed: the program has {warnings} warning{plural}, which --warnings-as-errors makes errors"
                ),
            ),
        ));
    }
    if options.dependency_warnings_as_errors && dependency_warnings > 0 {
        let plural = if dependency_warnings == 1 { "" } else { "s" };
        return Err((
            1,
            Diagnostic::error(
                "EXN-WARNINGS",
                format!(
                    "compilation failed: --dependency-warnings-as-errors rejected {dependency_warnings} dependency warning{plural}"
                ),
            ),
        ));
    }
    if matches!(options.action, Action::Build | Action::Run)
        && options.link_target == LinkTarget::Host
        && options.profile != ApplicationProfile::Small
        && sdk.map_or_else(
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
    if program.uses_regex_jit()
        && (cfg!(target_family = "wasm")
            || sdk.is_some()
            || matches!(options.link_target, LinkTarget::Cross(_)))
    {
        return Err((
            1,
            Diagnostic::error(
                "EXN-TARGET",
                "ExNative.Regex requires a host build with PCRE2 JIT",
            ),
        ));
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
    program.leave_out_unused_values();
    Ok(program)
}
