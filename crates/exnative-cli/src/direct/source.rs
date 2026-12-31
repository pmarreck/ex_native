//! Parse source and keep its structured warnings and syntax errors.
use super::{Diagnostic, Failure, Span, Term, warning};
use exnative_syntax::parse::{Options, ParseError, string_to_quoted_with_warnings};

impl super::Compilation {
    // Only application sources contribute declared modules and the
    // token sites of tuple values. Link library definitions afterward.
    pub(super) fn index_source(&mut self) {
        for file in &mut self.references {
            self.project.tuple_sites.take_from(&mut file.tuple_sites);
        }
        self.project.source_modules = self
            .references
            .iter()
            .flat_map(|file| file.definitions.iter().cloned())
            .collect();
    }
}

pub(super) fn parse(file: &str, text: &str) -> Result<(Term, Vec<Diagnostic>), String> {
    parse_source(file, text).map_err(|failure| failure.0.message.clone())
}

pub(super) fn parse_source(file: &str, text: &str) -> Result<(Term, Vec<Diagnostic>), Failure> {
    let options = Options {
        columns: true,
        token_metadata: true,
    };
    let (parsed, warnings) = string_to_quoted_with_warnings(text, file, options);
    let forms = parsed.map_err(|error| match error {
        ParseError::Unsupported(reason) => Failure(Diagnostic::error(
            "EXN-UNSUPPORTED",
            format!("{file}: unsupported syntax: {reason}"),
        )),
        ParseError::Syntax(reason) => {
            let mut diagnostic =
                Diagnostic::error("EXN-SOURCE", format!("{file}: syntax error: {reason}"));
            if let Some((line, column)) = reason.position() {
                diagnostic = diagnostic.at(&Span {
                    file: file.to_owned(),
                    line: line as u32,
                    column: column.unwrap_or(1) as u32,
                    end_line: None,
                    end_column: None,
                });
            }
            Failure(diagnostic)
        }
    })?;
    let diagnostics: Vec<_> = warnings
        .into_iter()
        .map(|w| warning(file, w.line as u32, w.column.map(|c| c as u32), w.message))
        .collect();
    Ok((forms, diagnostics))
}

#[test]
fn project_syntax_error_identifies_the_opening_token() {
    let failure = parse_source("lib/entry.ex", "defmodule Broken do\n  def main(\n").unwrap_err();
    assert_eq!(failure.0.code, "EXN-SOURCE");
    assert!(failure.0.message.contains("missing terminator"));
    let span = failure.0.span.as_ref().unwrap();
    assert_eq!(
        (span.file.as_str(), span.line, span.column),
        ("lib/entry.ex", 2, 11)
    );
}

#[test]
fn standalone_syntax_error_survives_lowering() {
    let Err(failure) = super::lower(
        "broken.ex",
        "defmodule Incomplete do\n",
        Some(Default::default()),
    ) else {
        panic!("incomplete standalone module was accepted");
    };
    assert_eq!(failure.0.code, "EXN-SOURCE");
    let span = failure.0.span.as_ref().unwrap();
    assert_eq!(
        (span.file.as_str(), span.line, span.column),
        ("broken.ex", 1, 22)
    );
}

pub(super) fn failure(file: &str, error: super::Stop) -> Failure {
    match error {
        super::Stop::Error(error) => diagnostic(file, &[error], None),
        super::Stop::Raised(error) => diagnostic(file, &[], Some(&error)),
        other => super::stopped(file, other).into(),
    }
}

pub(super) fn rejected(file: &str, rejection: exnative_expander::Rejection) -> Failure {
    diagnostic(file, &rejection.errors, rejection.raised.as_ref())
}

// Keep additional errors in the report. The CLI can highlight one span
// per diagnostic, so take its location from the first source error.
fn diagnostic(
    file: &str,
    errors: &[super::ExpansionError],
    raised: Option<&exnative_expander::Exception>,
) -> Failure {
    let mut messages: Vec<_> = errors
        .iter()
        .cloned()
        .map(|error| super::expansion_error(file, error))
        .collect();
    let detail = raised.and_then(|error| error.detail.as_deref());
    if let Some(exception) = raised {
        messages.push(match detail {
            Some(error) => super::expansion_error(file, error.clone()),
            None => format!("{file}: {} raised during expansion", exception.module),
        });
    }
    let mut error = Diagnostic::error("EXN-SOURCE", messages.join("\n"));
    if let Some(first) = errors.first().or(detail)
        && let Ok(line) = u32::try_from(first.line)
        && line != 0
    {
        let column = first
            .column
            .and_then(|value| u32::try_from(value).ok())
            .unwrap_or(1);
        let end_column = first.width.and_then(|width| column.checked_add(width));
        error = error.at(&Span {
            file: file.to_owned(),
            line,
            column,
            end_line: end_column.map(|_| line),
            end_column,
        });
    }
    Failure(error)
}

#[test]
fn undefined_function_highlights_the_identifier_in_an_unreachable_body() {
    let text = "defmodule Broken do\n  def main, do: :ok\n  def uncalled, do: missing()\nend";
    let failure = super::lower("invalid.ex", text, Some(Default::default()))
        .err()
        .unwrap();
    assert_eq!(failure.0.code, "EXN-SOURCE");
    assert!(failure.0.message.contains("missing/0"));
    let span = failure.0.span.as_ref().unwrap();
    assert_eq!((span.line, span.column), (3, 21));
    assert_eq!((span.end_line, span.end_column), (Some(3), Some(28)));
}

#[test]
fn macro_runtime_error_reaches_the_invocation() {
    let text = r#"defmodule RaiseMacro do
  defmacro explode, do: raise("expansion failed")
end
defmodule BrokenExpansion do
  require RaiseMacro
  def main, do: RaiseMacro.explode()
end"#;
    let failure = super::lower("expand.ex", text, Some(Default::default()))
        .err()
        .unwrap();
    assert_eq!(failure.0.code, "EXN-SOURCE", "{:?}", failure.0);
    assert!(failure.0.message.contains("expansion failed"));
    assert_eq!(failure.0.span.as_ref().unwrap().line, 6);
}

#[test]
fn uppercase_regex_warns_even_in_a_pruned_function() {
    let text = "defmodule Sigils do\n  def main, do: ~r/item/\n  def other, do: ~R/item/\nend";
    let program = super::lower("sigils.ex", text, Some(Default::default())).unwrap();
    let deprecated: Vec<_> = program
        .warnings
        .iter()
        .filter(|warning| warning.message.contains("~R/.../ is deprecated"))
        .collect();
    assert_eq!(deprecated.len(), 1);
    assert_eq!(deprecated[0].span.as_ref().unwrap().line, 3);
}

#[test]
fn kept_and_attributed_definitions_use_the_compilation_directory() {
    let source = r#"defmodule Provider do
  defmacro __using__(_) do
    quote location: :keep do
      def kept, do: __ENV__.file
    end
  end
end
defmodule Client do
  use Provider
  @file __ENV__.file
  def attributed, do: __ENV__.file
end"#;
    // A process can start at the filesystem root, where a sibling
    // directory would still be inside the compilation directory.
    for (root, file, expected) in [
        ("/work/app", "/work/app/provider.ex", "provider.ex"),
        ("/work/app", "provider.ex", "provider.ex"),
        (
            "/work/app",
            "/work/sibling/provider.ex",
            "/work/sibling/provider.ex",
        ),
        ("/", "/work/sibling/provider.ex", "work/sibling/provider.ex"),
    ] {
        let (forms, warnings) = parse_source(file, source).unwrap();
        let mut flow = super::receivers::Flow::default();
        flow.enter(0, &forms);
        let mut refs = super::Lowering::default();
        refs.report.source.files.push(file.into());
        let result =
            super::expand_file_from(&forms, file, std::path::Path::new(root), Default::default())
                .unwrap();
        let program = super::translate(file, result, warnings, refs, &mut flow, false).unwrap();
        for name in ["kept", "attributed"] {
            let function = program.functions.iter().find(|f| f.name == name).unwrap();
            assert_eq!(
                function.span.file, expected,
                "{name} from {file} under {root}"
            );
        }
    }
}

#[test]
fn only_evaluated_module_output_is_reported() {
    let source = r#"defmodule Output do
  IO.write("compile ")
  IO.puts("phase")
  def main, do: IO.puts("run phase")
end"#;
    let program = super::lower("output.ex", source, Some(Default::default())).unwrap();
    assert_eq!(program.warnings.len(), 1);
    let output = &program.warnings[0];
    assert_eq!(output.code, "EXN-FRONTEND-OUTPUT");
    assert_eq!(output.severity, "info");
    assert_eq!(output.message, "stdout: compile phase");
}

#[test]
fn repeated_guard_argument_mismatch_reports_the_invocation() {
    let source = "defmodule BadGuard do\n  defguard repeated(x, x) when x > 0\n  def run, do: repeated(1, 2)\nend";
    let failure = super::lower("guard.ex", source, Some(Default::default()))
        .err()
        .unwrap();
    assert_eq!(failure.0.code, "EXN-SOURCE");
    assert_eq!(
        failure.0.message,
        "guard.ex:3:16: ** (FunctionClauseError) no function clause matching in BadGuard.repeated/2"
    );
    let span = failure.0.span.as_ref().unwrap();
    assert_eq!((span.line, span.column), (3, 16));
}

#[test]
fn invalid_conditional_keys_report_argument_errors_at_the_call() {
    for name in ["if", "unless"] {
        for keys in [
            "oops: 1, else: 2",
            "else: 1, do: 2",
            "do: 1, else: 2, else: 3",
        ] {
            let text =
                format!("defmodule Malformed do\n  def main, do: {name}(false, {keys})\nend");
            let failure = super::lower("options.ex", &text, Some(Default::default()))
                .err()
                .unwrap();
            assert_eq!(failure.0.code, "EXN-SOURCE");
            assert_eq!(
                failure.0.message,
                format!(
                    "options.ex:2:17: ** (ArgumentError) invalid or duplicate keys for {name}, only \"do\" and an optional \"else\" are permitted"
                )
            );
        }
    }
}

#[test]
fn script_super_reports_the_source_scope() {
    let error = super::lower("outside.exs", "super()", Some(Default::default()))
        .err()
        .unwrap();
    assert_eq!(error.0.code, "EXN-SOURCE");
    assert_eq!(
        error.0.message,
        "outside.exs:1:1: cannot invoke super outside module"
    );
}

#[test]
fn server_options_run_once_while_the_definition_is_stored() {
    let source = r#"defmodule Once do
  use GenServer, id: (IO.puts("at compile time"); :child)
  def init(x), do: {:ok, x}
  def main, do: {child_spec(:arg), child_spec(:arg)}
end"#;
    let program = super::lower("once.ex", source, Some(Default::default())).unwrap();
    assert_eq!(program.warnings.len(), 1);
    assert_eq!(program.warnings[0].code, "EXN-FRONTEND-OUTPUT");
    assert_eq!(program.warnings[0].message, "stdout: at compile time");
}

#[test]
fn child_options_preserve_effects_even_for_overwritten_keys() {
    // bind_quoted evaluates the full list in order at definition time.
    // The project comparison checks runtime transcripts against Elixir.
    // Compiler output is separate, so spell out its expected order here.
    let ordered = "stdout: first\nmiddle\nlast";
    let cases = [
        (
            r#"id: (IO.puts("first"); :old), shutdown: (IO.puts("middle"); 511),
               id: (IO.puts("last"); {:worker, [], nil})"#,
            ordered,
        ),
        (
            r#"id: (IO.puts("first"); :old), unknown_option: (IO.puts("middle"); 1),
               id: (IO.puts("last"); :new)"#,
            ordered,
        ),
        (
            r#"Keyword.put([id: :old], :id, (IO.puts("computed"); {:worker, [], nil}))"#,
            "stdout: computed",
        ),
    ];
    for provider in [
        "GenServer",
        "Agent",
        "Task",
        "Supervisor",
        "DynamicSupervisor",
    ] {
        let init = match provider {
            "GenServer" => "def init(x), do: {:ok, x}",
            "Supervisor" | "DynamicSupervisor" => "def init(_), do: :ignore",
            _ => "",
        };
        for (options, expected) in cases {
            let source = format!(
                r#"defmodule Ordered do
  use {provider}, {options}
  {init}
  def main, do: {{child_spec(:one), child_spec(:two)}}
end"#
            );
            let program = super::lower("ordered.ex", &source, Some(Default::default())).unwrap();
            let output: Vec<_> = program
                .warnings
                .iter()
                .filter(|w| w.code == "EXN-FRONTEND-OUTPUT")
                .map(|w| w.message.as_str())
                .collect();
            assert_eq!(output, [expected], "{provider}: {options}");
        }
    }
}

#[test]
fn generated_server_init_warns_at_the_module() {
    let source = "\ndefmodule ImplicitInit do\n  use GenServer\n  def main, do: init(7)\nend";
    let program = super::lower("implicit.ex", source, Some(Default::default())).unwrap();
    assert_eq!(program.warnings.len(), 1);
    let diagnostic = &program.warnings[0];
    assert!(diagnostic.message.contains("function init/1 required by behaviour GenServer is not implemented (in module ImplicitInit)"));
    assert_eq!(diagnostic.span.as_ref().unwrap().line, 2);
}

#[test]
fn child_options_are_captured_once_even_with_a_namesake_helper() {
    let source = r#"defmodule ExNative.Macros.ChildSpec do
  def overrides(_, _), do: raise("wrong helper")
end
defmodule Once do
  use Task, id: (IO.puts("defining"); :task)
  def main, do: {child_spec(:one), child_spec(:two)}
end"#;
    let program = super::lower("once.ex", source, Some(Default::default())).unwrap();
    assert_eq!(program.warnings.len(), 1);
    assert_eq!(program.warnings[0].code, "EXN-FRONTEND-OUTPUT");
    assert_eq!(program.warnings[0].message, "stdout: defining");
}

#[test]
fn unsupported_debug_forms_name_the_macro_instead_of_internal_helpers() {
    for (body, expected) in [
        ("dbg(1)\n  def main, do: :ok", "dbg outside a function"),
        (
            "def main, do: dbg(1, IO.inspect(limit: 2))",
            "literal inspection options",
        ),
        (
            "def main, do: dbg(1, syntax_colors: [atom: :red])",
            "custom syntax colors",
        ),
    ] {
        let text = format!("defmodule DebugEntry do\n  {body}\nend");
        let error = super::lower("debug.ex", &text, Some(Default::default()))
            .err()
            .unwrap()
            .0;
        assert!(error.message.contains(expected), "{}", error.message);
        assert!(!error.message.contains("exnative_debug"));
        assert!(!error.message.contains("__dbg__"));
    }
}
