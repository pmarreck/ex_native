#!/usr/bin/env bash
# Checks that the frontend parses with ExNative's own parser
# (frontend/parser.exs, through `exn parsed` in crates/exnative-cli/src/parsed.rs):
#
# - `exn parsed` gives the tree, error and warnings of pinned Elixir's two
#   parse steps (those of Code.string_to_quoted/2) in each option set, and
#   declines source the parser does not handle;
# - `exn check` reports a single file's parse warnings and syntax errors as
#   Elixir words and places them, and reports as unsupported a string that
#   Elixir's parser takes but this parser declines (a Prepend character
#   before an interpolation, with columns), which shows that the compiler's
#   parser, not Elixir's, parsed it; when the parser handles that string,
#   this case needs another such input;
# - the frontend run on its own parses with the program EXN_PARSER names;
# - the macro evidence of a project's module, which parses its file again,
#   emits none of the file's warnings a second time.
#
# Usage: frontend-parse.sh EXN FRONTEND PROGRESS_LIMIT CLI_HELPERS
# EXN is the compiler, FRONTEND the frontend's sources, and PROGRESS_LIMIT
# and CLI_HELPERS are tests/progress-limit.sh and tests/cli-helpers.sh,
# which give each compiler and frontend run the idle limit.
set -euo pipefail
exn=$1 frontend=$2 limit=$3 helpers=$4
work=$(mktemp -d)
trap 'rm -rf -- "${work:?}"' EXIT
fail() { printf 'frontend parse check failed: %s\n' "$*" >&2; exit 1; }
limited() { bash "$limit" "$helpers" 60 5m "$@"; }
cd "$work"

printf 'defmodule Warned do\n  def main do\n    IO.puts(:"ok")\n    IO.puts('"'"'abc'"'"')\n    IO.puts(not 1 in [2])\n  end\nend\n' > warned.ex
printf 'x = [1, 2\n' > unclosed.ex
printf 'f(1 2)\n' > rejected.ex
printf 'defmodule Prepend do\n  def main, do: IO.puts("\xd8\x80#{1}")\nend\n' > prepend.ex

# `exn parsed` against Elixir's parse steps, warnings included, in the order
# :elixir.emit_warnings/3 takes them.
cat > compare.exs <<'EOF'
[exn | files] = System.argv()

expected = fn file, options ->
  chars = to_charlist(File.read!(file))

  case :elixir.string_to_tokens(chars, 1, 1, file, options) do
    {:error, error} -> {:error, error, []}
    {:ok, tokens, tokenizer} ->
      case :elixir.tokens_to_quoted(tokens, file, options) do
        {:ok, quoted, parser} -> {:ok, quoted, parser ++ tokenizer}
        {:error, error} -> {:error, error, tokenizer}
      end
  end
end

texts = fn {status, value, warnings} ->
  {status, value, Enum.map(warnings, fn {location, message} -> {location, IO.chardata_to_string(message)} end)}
end

# The three option sets of the parser comparisons: single files parse with
# tokens, a project's files with columns alone.
sets = [
  {"tokens", [columns: true, token_metadata: true], ["--columns", "--token-metadata"]},
  {"columns", [columns: true], ["--columns"]},
  {"plain", [], []}
]

for file <- files, {set, options, flags} <- sets do
  {_, 0} = System.cmd(exn, ["parsed"] ++ flags ++ [file, "parsed.etf"])
  ours = :erlang.binary_to_term(File.read!("parsed.etf"))

  cond do
    file == "prepend.ex" and options != [] ->
      match?({:unsupported, "columns after a Prepend character" <> _, []}, ours) ||
        raise "exn parsed did not decline #{file} (#{set}): #{inspect(ours)}"

    texts.(ours) == texts.(expected.(file, options)) ->
      :ok

    true ->
      raise "exn parsed differs from Elixir on #{file} (#{set}):\n#{inspect(ours)}\n#{inspect(expected.(file, options))}"
  end
end

{_, 0} = System.cmd(exn, ["parsed", "warned.ex", "parsed.etf"])
{_, _, warnings} = :erlang.binary_to_term(File.read!("parsed.etf"))
3 = length(warnings)
IO.puts("exn parsed gives Elixir's trees, errors and warnings")
EOF
limited elixir compare.exs "$exn" warned.ex unclosed.ex rejected.ex prepend.ex > compare.out ||
    fail "exn parsed: $(cat compare.out)"

expect_check() {
    local file=$1 status=$2 actual
    shift 2
    actual=0
    HOME="$work" limited "$exn" check --native "$file" > "$file.out" 2>&1 || actual=$?
    [[ $actual == "$status" ]] || { cat "$file.out" >&2; fail "exn check $file exited $actual, not $status"; }
    for line in "$@"; do
        grep -Fxq -- "$line" "$file.out" || { cat "$file.out" >&2; fail "exn check $file did not print: $line"; }
    done
}
expect_check warned.ex 0 \
    'warning[EXN-SOURCE]: found quoted atom "ok" but the quotes are not required. Atoms made exclusively of ASCII letters, numbers, underscores, beginning with a letter or underscore, and optionally ending with ! or ? do not require quotes' \
    '  --> warned.ex:3:13' \
    'warning[EXN-SOURCE]: using single-quoted strings to represent charlists is deprecated.' \
    '  --> warned.ex:4:13' \
    'warning[EXN-SOURCE]: "not expr1 in expr2" is deprecated, use "expr1 not in expr2" instead' \
    '  --> warned.ex:5:19'
[[ $(grep -c '^warning' warned.ex.out) == 3 ]] || { cat warned.ex.out >&2; fail 'exn check warned.ex did not warn three times'; }
expect_check unclosed.ex 1 \
    'error[EXN-SOURCE]: token missing on unclosed.ex:1:10:' \
    '    error: missing terminator: ]'
expect_check rejected.ex 1 \
    'error[EXN-SOURCE]: invalid syntax found on rejected.ex:1:5:' \
    '    error: syntax error before: "2"'
expect_check prepend.ex 1 \
    "error[EXN-SOURCE]: unsupported source for ExNative's parser: columns after a Prepend character in a string at 1:1"

# The frontend on its own: EXN_PARSER names the parser, and without it the
# frontend parses with Elixir's.
printf 'defmodule FromSource do\n  def main, do: :ok\nend\n' > source.ex
cat > stub-tree.exs <<'EOF'
quoted = Code.string_to_quoted!("defmodule FromParser do\n  def main, do: :ok\nend\n", columns: true, token_metadata: true)
File.write!("stub.etf", :erlang.term_to_binary({:ok, quoted, []}))
EOF
elixir stub-tree.exs
# shellcheck disable=SC2016 # the stub's own arguments stay unexpanded
printf '#!%s\nexec cp %q "${!#}"\n' "$BASH" "$work/stub.etf" > stub-parser
chmod +x stub-parser
cat > capture.exs <<'EOF'
{{:ok, %{modules: modules}}, []} = ExNative.Frontend.Capture.compile(File.read!("source.ex"), "source.ex")
IO.puts(inspect(Map.keys(modules)))
EOF
EXN_PARSER="$work/stub-parser" limited elixir -r "$frontend/capture.exs" capture.exs > stubbed.out
grep -Fxq '[FromParser]' stubbed.out || fail "the frontend did not parse with EXN_PARSER: $(cat stubbed.out)"
env -u EXN_PARSER bash "$limit" "$helpers" 60 5m elixir -r "$frontend/capture.exs" capture.exs > alone.out
grep -Fxq '[FromSource]' alone.out || fail "the frontend alone did not parse with Elixir's parser: $(cat alone.out)"

# A project's module: compiling its file reports the warning once; the
# macro evidence parses the file again and must report nothing.
cat > evidence.exs <<'EOF'
alias ExNative.Frontend.OriginalMacroEvidence
File.write!("model.ex", "defmodule Model do\n  def tag, do: :\"ok\"\nend\n")
{{[{module, beam}], trace}, [_compiled]} =
  Code.with_diagnostics(fn -> OriginalMacroEvidence.capture(fn -> Code.compile_file("model.ex") end) end)
{result, again} = Code.with_diagnostics(fn -> OriginalMacroEvidence.from_project(trace, module, beam, "model.ex") end)
match?({:ok, _, _}, result) || raise "the macro evidence did not parse model.ex: #{inspect(result)}"
again == [] || raise "the macro evidence reported warnings again: #{inspect(again)}"
IO.puts("the macro evidence reports no warning again")
EOF
limited elixir -r "$frontend/capture.exs" evidence.exs > evidence.out ||
    fail "macro evidence: $(cat evidence.out)"

printf 'the frontend parses with the compiler'"'"'s parser: Elixir'"'"'s trees, warnings and errors, and unsupported source declined\n'
