//! Internal differential-test driver. A call owns a fresh source capture
//! for exactly one target. It accepts pairs of action and explicit entry.
//! A source or protocol failure ends the call. Each successful analysis
//! or ordinary rejection has its own JSON line in request order.
use crate::{Diagnostic, Failure, capture, direct, internal, invocation, parse, prepare};
use serde::Serialize;
use std::io::{self, Write};
use std::process::ExitCode;

#[derive(Serialize)]
struct Response<'a> {
    action: &'a str,
    entry: &'a str,
    status: u8,
    diagnostics: Vec<&'a Diagnostic>,
    report: Option<serde_json::Value>,
}

pub(crate) fn run(args: &[String]) -> Result<ExitCode, Failure> {
    let [source, target, requests @ ..] = args else {
        return Err(invocation("expected source, target and entry requests"));
    };
    if !matches!(target.as_str(), "--native" | "--actor") || source.starts_with("--") {
        return Err(invocation("expected source and --native or --actor"));
    }
    let strict = requests
        .first()
        .is_some_and(|s| s == "--warnings-as-errors");
    let requests = &requests[usize::from(strict)..];
    if requests.is_empty() || !requests.len().is_multiple_of(2) {
        return Err(invocation("expected pairs of command and entry"));
    }
    let mut frontend = Vec::new();
    let mut shared = None;
    let mut out = io::stdout().lock();
    for [action, entry] in requests.as_chunks::<2>().0 {
        if !matches!(action.as_str(), "check" | "explain-reachability") || entry.starts_with("--") {
            return Err(invocation(
                "expected check or explain-reachability and an entry",
            ));
        }
        let mut args = vec![
            action.clone(),
            source.clone(),
            target.clone(),
            "--entry".into(),
            entry.clone(),
            "--diagnostics".into(),
            "json".into(),
        ];
        if strict {
            args.push("--warnings-as-errors".into());
        }
        let mut options = parse(&args)?;
        let captured = match &mut shared {
            Some(captured) => captured,
            None => shared.insert(capture(
                &options.source,
                None,
                None,
                options.entry.as_ref(),
                options.target,
                true,
                |warning| frontend.push(warning),
            )?),
        };
        let mut local = Vec::new();
        let result = prepare::analyze(captured, &mut options, None, true, |warning| {
            local.push(warning)
        });
        let (status, report) = match result {
            Ok(program) if action == "explain-reachability" => (
                0,
                Some(direct::explain(&program, &captured.references).map_err(internal)?),
            ),
            Ok(_) => (0, None),
            Err((1, diagnostic)) => {
                local.push(diagnostic);
                (1, None)
            }
            Err(failure) => return Err(failure),
        };
        let response = Response {
            action,
            entry,
            status,
            report,
            diagnostics: frontend.iter().chain(&local).collect(),
        };
        serde_json::to_writer(&mut out, &response).map_err(internal)?;
        writeln!(out).map_err(internal)?;
    }
    Ok(ExitCode::SUCCESS)
}
