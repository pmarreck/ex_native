//! The evaluator against its oracle (docs/plan_context/native-evaluator.md):
//!
//!   evaluator-compare --recordings DIR --cases DIR [--evaluated FILE]
//!                     [--write-evaluated FILE]
//!
//! For each case `NAME.ex` under --cases, parses it with ExNative's parser,
//! expands it with ExNative's expander, loads the modules it expands into
//! ExNative's evaluator and runs each recorded module's `run/0`, comparing
//! what it returns or raises with what pinned Elixir did, recorded in
//! `DIR/NAME.etf` (tests/evaluator/oracle.exs): `{:ok, value}` or
//! `{:raised, class, reason}`, compared as values by exact equality. A
//! module the expander or the evaluator does not handle yet is
//! unsupported, with the reason, never compared.
//!
//! It fails when a recording cannot be read, a case does not parse or
//! expand as one Elixir compiled, a result differs, or the modules that
//! evaluate as Elixir does are not exactly those --evaluated lists (one
//! `CASE MODULE` line each, sorted).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use exnative_eval::{Program, Stop, Value, order};
use exnative_expander::{Expansion, expand_file};
use exnative_expander_tools::lists;
use exnative_syntax::diff::{elixir_like, first_difference};
use exnative_syntax::etf;
use exnative_syntax::parse::{Options, string_to_quoted};
use exnative_syntax::term::Term;

struct Args {
    recordings: PathBuf,
    cases: PathBuf,
    evaluated: Option<PathBuf>,
    write_evaluated: Option<PathBuf>,
}

#[derive(Default)]
struct Tally {
    evaluated: Vec<String>,
    unsupported: BTreeMap<String, Vec<String>>,
    failures: usize,
}

fn main() {
    let args = match parse_args() {
        Ok(args) => args,
        Err(message) => {
            eprintln!("evaluator-compare: {message}");
            std::process::exit(2);
        }
    };
    let mut tally = Tally::default();
    let mut cases: Vec<String> = match std::fs::read_dir(&args.cases) {
        Ok(entries) => entries
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|name| name.ends_with(".ex"))
            .collect(),
        Err(error) => {
            eprintln!(
                "evaluator-compare: cannot read {}: {error}",
                args.cases.display()
            );
            std::process::exit(2);
        }
    };
    cases.sort();
    for case in &cases {
        compare_case(&args, case, &mut tally);
    }
    tally.evaluated.sort();
    tally.failures += lists::check(
        &tally.evaluated,
        args.evaluated.as_deref(),
        args.write_evaluated.as_deref(),
        "evaluates as Elixir does",
    );
    let unsupported: usize = tally.unsupported.values().map(Vec::len).sum();
    println!(
        "evaluator comparison: {} cases: {} modules evaluate as Elixir does, {unsupported} unsupported, {} failures",
        cases.len(),
        tally.evaluated.len(),
        tally.failures
    );
    for (reason, modules) in &tally.unsupported {
        println!("  unsupported, {} modules: {reason}", modules.len());
    }
    if tally.failures > 0 {
        std::process::exit(1);
    }
}

fn parse_args() -> Result<Args, String> {
    let (mut recordings, mut cases, mut evaluated, mut write_evaluated) = (None, None, None, None);
    let mut argv = std::env::args().skip(1);
    while let Some(flag) = argv.next() {
        let mut value = || {
            argv.next()
                .map(PathBuf::from)
                .ok_or(format!("{flag} needs a value"))
        };
        match flag.as_str() {
            "--recordings" => recordings = Some(value()?),
            "--cases" => cases = Some(value()?),
            "--evaluated" => evaluated = Some(value()?),
            "--write-evaluated" => write_evaluated = Some(value()?),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(Args {
        recordings: recordings.ok_or("--recordings is required")?,
        cases: cases.ok_or("--cases is required")?,
        evaluated,
        write_evaluated,
    })
}

fn compare_case(args: &Args, case: &str, tally: &mut Tally) {
    let name = case.strip_suffix(".ex").unwrap_or(case);
    let recorded = match read_recording(&args.recordings.join(format!("{name}.etf"))) {
        Ok(recorded) => recorded,
        Err(message) => {
            println!("FAILED {case}: {message}");
            tally.failures += 1;
            return;
        }
    };
    let unsupported_all = |why: String, tally: &mut Tally| {
        for (module, _) in &recorded {
            tally
                .unsupported
                .entry(why.clone())
                .or_default()
                .push(format!("{case} {module}"));
        }
    };
    let source = match std::fs::read_to_string(args.cases.join(case)) {
        Ok(source) => source,
        Err(error) => {
            println!("FAILED {case}: cannot read its source: {error}");
            tally.failures += 1;
            return;
        }
    };
    // As the oracle's `Code.compile_file/1` parses it, with the compiler's
    // parser options, `[columns: true]`: code a case quotes at run time
    // holds no token metadata.
    let options = Options {
        columns: true,
        token_metadata: false,
    };
    let quoted = match string_to_quoted(&source, case, options) {
        Ok(quoted) => quoted,
        Err(error) => {
            println!("FAILED {case}: the parser rejects a case Elixir compiled: {error:?}");
            tally.failures += 1;
            return;
        }
    };
    let modules = match expand_file(&quoted, case) {
        Ok(Expansion::Modules { modules, .. }) => modules,
        Ok(Expansion::Rejected(rejection)) => {
            println!("FAILED {case}: the expander rejects a case Elixir compiled: {rejection:?}");
            tally.failures += 1;
            return;
        }
        Err(exnative_expander::Stop::Unsupported(why)) => {
            return unsupported_all(format!("the expander: {why}"), tally);
        }
        Err(stop) => {
            println!("FAILED {case}: the expansion stopped: {stop:?}");
            tally.failures += 1;
            return;
        }
    };
    let mut program = Program::new();
    let mut declined = BTreeMap::new();
    for module in &modules {
        match &module.payload {
            Ok(payload) => {
                if let Err(stop) = program.load(&module.name, payload) {
                    declined.insert(module.name.clone(), format!("loading: {}", reason(&stop)));
                }
            }
            Err(stop) => {
                declined.insert(module.name.clone(), format!("the expander: {stop:?}"));
            }
        }
    }
    for (module, expected) in &recorded {
        let label = format!("{case} {module}");
        if let Some(why) = declined.get(module) {
            tally
                .unsupported
                .entry(why.clone())
                .or_default()
                .push(label);
            continue;
        }
        let actual = match program.call(module, "run", Vec::new(), false) {
            Ok(value) => Value::tuple(vec![Value::atom("ok"), value]),
            Err(Stop::Raised { class, reason, .. }) => Value::tuple(vec![
                Value::atom("raised"),
                Value::atom(class.name()),
                reason,
            ]),
            Err(Stop::Unsupported(why)) => {
                tally.unsupported.entry(why).or_default().push(label);
                continue;
            }
        };
        if order::exactly_equal(expected, &actual) {
            tally.evaluated.push(label);
        } else {
            println!("FAILED {label}: {}", mismatch(expected, &actual));
            tally.failures += 1;
        }
    }
}

/// Where two results first differ, as Elixir prints terms.
fn mismatch(expected: &Value, actual: &Value) -> String {
    let (Some(expected), Some(actual)) = (expected.to_term(), actual.to_term()) else {
        return format!("Elixir {expected:?}, ours {actual:?}");
    };
    match first_difference(&expected, &actual) {
        Some((path, theirs, ours)) => format!(
            "at {path}: Elixir {}, ours {}",
            elixir_like(&theirs),
            elixir_like(&ours)
        ),
        None => format!(
            "Elixir {}, ours {}, which differ only exactly",
            elixir_like(&expected),
            elixir_like(&actual)
        ),
    }
}

fn reason(stop: &Stop) -> String {
    match stop {
        Stop::Unsupported(why) => why.clone(),
        Stop::Raised { class, reason, .. } => format!("{} {reason:?}", class.name()),
    }
}

/// A recording: `[{module, result}]`, each result a value.
fn read_recording(path: &Path) -> Result<Vec<(String, Value)>, String> {
    let bytes =
        std::fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let term = etf::decode(&bytes)
        .map_err(|error| format!("cannot decode {}: {error:?}", path.display()))?;
    let Term::List { items, tail: None } = term else {
        return Err(format!("{} does not hold a list", path.display()));
    };
    items
        .into_iter()
        .map(|item| match item {
            Term::Tuple(pair) if pair.len() == 2 => match (&pair[0], Value::from_term(&pair[1])) {
                (Term::Atom(module), Some(result)) => Ok((module.clone(), result)),
                _ => Err(format!(
                    "{} holds a result the evaluator cannot represent",
                    path.display()
                )),
            },
            _ => Err(format!(
                "{} holds an entry that is not {{module, result}}",
                path.display()
            )),
        })
        .collect()
}
