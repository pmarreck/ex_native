//! The modules a source expands into, against those Elixir recorded for
//! it: each must be one the expander defines with equal payloads, the
//! modules that match counting toward --matching, and the warnings of a
//! source whose modules all match must be Elixir's: those recorded beside
//! a program, or none for a module of the standard library, which the
//! frontend compiles only without a diagnostic.

use std::collections::BTreeMap;
use std::rc::Rc;

use exnative_expander::project::{Project, Source};
use exnative_expander::state::Loader;
use exnative_expander::{Expansion, Stop, library::Library, scripts};
use exnative_syntax::diff::elixir_like;
use exnative_syntax::parse::{Options, ParseError, string_to_quoted};
use exnative_syntax::term::Term;

use crate::compare::{canonical, normalize};
use crate::difference::difference;
use crate::{Args, Tally, warned};

/// What the expander may read for a `Code.require_file/2`: the files
/// `--require-source` names, each by the path a source resolves.
pub(crate) fn loader(args: &Args) -> Loader {
    let files: BTreeMap<String, std::path::PathBuf> =
        args.require_sources.iter().cloned().collect();
    Loader(Rc::new(move |path: &str| {
        files
            .get(path)
            .and_then(|file| std::fs::read_to_string(file).ok())
    }))
}

/// How the frontend compiles a source.
#[derive(Clone, Copy)]
pub enum Kind<'a> {
    /// A program: its statements wrapped as a script when it has any
    /// (`scripts.rs`), its warnings recorded beside it.
    Program,
    /// A module of ExNative's standard library, compiled as it is, parsed
    /// without its tokens' metadata.
    Library,
    /// A Mix source with separate project and application paths.
    Project {
        project: &'a Project,
        file: &'a str,
        relative: &'a str,
    },
}

pub fn compare_source(
    args: &Args,
    program: &str,
    source: &str,
    recorded: &[(String, Term)],
    kind: Kind<'_>,
    tally: &mut Tally,
) {
    // A module the program defines again is recorded once for each
    // definition, ordered by their payloads: it counts once, and matches
    // when the expander's definitions of it are the recorded ones.
    let mut theirs: BTreeMap<&str, Vec<&Term>> = BTreeMap::new();
    for (module, payload) in recorded {
        theirs.entry(module.as_str()).or_default().push(payload);
    }
    tally.modules += theirs.len();
    let unsupported_all = |reason: String, tally: &mut Tally| {
        for module in theirs.keys() {
            tally
                .unsupported
                .entry(reason.clone())
                .or_default()
                .push(format!("{program} {module}"));
        }
    };
    // A program parses as the frontend's compile path parses it, with its
    // tokens' metadata; a library module as `ExNative.Frontend.Parser`
    // parses it, with columns only.
    let options = Options {
        columns: true,
        token_metadata: matches!(kind, Kind::Program),
    };
    let quoted = match string_to_quoted(source, program, options) {
        Ok(quoted) => quoted,
        Err(ParseError::Unsupported(reason)) => {
            return unsupported_all(format!("the parser: {reason}"), tally);
        }
        Err(ParseError::Syntax(error)) => {
            println!("FAILED {program}: the parser rejects a program Elixir compiled: {error:?}");
            tally.failures += 1;
            return;
        }
    };
    if program.ends_with(".exn") {
        return unsupported_all(
            "a .exn program, whose entry annotations the frontend edits".into(),
            tally,
        );
    }
    let wrapped = match kind {
        Kind::Program => scripts::split_script_entry(&quoted, program),
        Kind::Library | Kind::Project { .. } => Ok((quoted, None)),
    };
    let compilation = match wrapped {
        Ok((compilation, _entry)) => compilation,
        Err(Stop::Unsupported(reason)) => return unsupported_all(reason, tally),
        Err(stop) => {
            println!("FAILED {program}: the script's wrapping stopped: {stop:?}");
            tally.failures += 1;
            return;
        }
    };
    // Compare the same bootstrap environment used to compile the library.
    let result = match kind {
        Kind::Project {
            project,
            file,
            relative,
        } => project.expand(
            &args.library,
            &Source {
                forms: &compilation,
                file,
                relative,
            },
            loader(args),
        ),
        Kind::Library => Library::bootstrap().expand(&compilation, program, loader(args)),
        Kind::Program => args.library.expand(&compilation, program, loader(args)),
    };
    let (expanded, warnings) = match result {
        Ok(Expansion::Modules {
            modules, warnings, ..
        }) => (modules, warnings),
        Ok(Expansion::Rejected(rejection)) => {
            println!(
                "FAILED {program}: the expander rejects a program Elixir compiled: {rejection:?}"
            );
            tally.failures += 1;
            return;
        }
        Err(Stop::Unsupported(reason)) => return unsupported_all(reason, tally),
        Err(stop) => {
            println!("FAILED {program}: the expansion stopped outside a module: {stop:?}");
            tally.failures += 1;
            return;
        }
    };
    let matched_before = tally.matching.len();
    let mut ours: BTreeMap<String, Vec<Result<Term, Stop>>> = BTreeMap::new();
    for module in expanded {
        ours.entry(module.name).or_default().push(module.payload);
    }
    for (module, payloads) in &theirs {
        let label = format!("{program} {module}");
        let Some(definitions) = ours.remove(*module) else {
            println!("FAILED {label}: recorded, but the expander defines no such module");
            tally.failures += 1;
            continue;
        };
        if definitions.len() != payloads.len() {
            println!(
                "FAILED {label}: Elixir defines it {} times, the expander {}",
                payloads.len(),
                definitions.len()
            );
            tally.failures += 1;
            continue;
        }
        let mut expanded = Vec::with_capacity(definitions.len());
        let mut stopped = None;
        for definition in definitions {
            match definition {
                Ok(payload) => expanded.push(normalize(canonical(payload))),
                Err(stop) => stopped = stopped.or(Some(stop)),
            }
        }
        match stopped {
            Some(Stop::Unsupported(reason)) => {
                tally.unsupported.entry(reason).or_default().push(label);
                continue;
            }
            Some(stop) => {
                println!("FAILED {label}: the expander stopped: {stop:?}");
                tally.failures += 1;
                continue;
            }
            None => {}
        }
        // Each recorded definition pairs with an equal one of the
        // expander's; the first that has none is shown against the first
        // left.
        let mut differs = None;
        for payload in payloads {
            match expanded
                .iter()
                .position(|ours| difference(payload, ours).is_none())
            {
                Some(at) => {
                    expanded.remove(at);
                }
                None => {
                    differs = difference(payload, &expanded[0]);
                    break;
                }
            }
        }
        match differs {
            None => tally.matching.push(label),
            Some((path, expected, actual)) => {
                println!(
                    "FAILED {label}: differs at {path}: Elixir {}, ours {}",
                    elixir_like(&expected),
                    elixir_like(&actual)
                );
                tally.failures += 1;
            }
        }
    }
    for module in ours.keys() {
        println!("FAILED {program} {module}: the expander defines a module Elixir did not record");
        tally.failures += 1;
    }
    let matched = tally.matching.len() - matched_before;
    if ours.is_empty() && matched == theirs.len() {
        match kind {
            Kind::Program if args.warned.is_some() => warned::compare(
                &args.recordings,
                "programs",
                program,
                &warnings,
                &mut tally.warnings,
            ),
            Kind::Program | Kind::Project { .. } => {}
            // Elixir emitted none: the frontend refuses a library module
            // whose compilation has a diagnostic.
            Kind::Library if !warnings.list.is_empty() || !warnings.checker.is_empty() => {
                println!(
                    "FAILED {program}: the expander warns, but Elixir compiles it without a diagnostic"
                );
                tally.failures += 1;
            }
            Kind::Library => {}
        }
    }
}
