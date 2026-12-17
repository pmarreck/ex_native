#!/usr/bin/env bash
# Checks that the frontend parses with ExNative's own parser
# (frontend/parser.exs, through `exn parsed` in crates/exnative-cli/src/parsed.rs):
#
# - `exn parsed` gives the tree, error and warnings of pinned Elixir's two
#   parse steps (those of Code.string_to_quoted/2) in each option set, and
#   declines source the parser does not handle;
# - `exn check` reports a single file's parse warnings and syntax errors as
#   Elixir words and places them, and parses with the compiler's own
#   parser: it names itself to the frontend in EXN_PARSER (a spy elixir,
#   which EXN_ELIXIR names, records the name it is given), and the
#   frontend parses with the program named there (a spy parser records
#   each parse it runs: the file once, and the frontend's other files),
#   which needs no input the parser declines, since it is to decline none;
# - the frontend run on its own parses with the program EXN_PARSER names;
# - a captured compile parses a file once, with the compiler's parser: the
#   macro evidence of its module reads the default arguments that parse
#   recorded, so that a macro call in one counts in the function the
#   default makes, and emits none of the file's warnings a second time,
#   while a module whose file no parse recorded stays unmeasured, which
#   shows that the evidence does not parse the file itself.
#
# Usage: frontend-parse.sh EXN FRONTEND PROGRESS_LIMIT CLI_HELPERS EXAMPLES
# EXN is the compiler, FRONTEND the frontend's sources, and PROGRESS_LIMIT
# and CLI_HELPERS are tests/progress-limit.sh and tests/cli-helpers.sh,
# which give each compiler and frontend run the idle limit.
set -euo pipefail
exn=$1 frontend=$2 limit=$3 helpers=$4 examples=$5
work=$(mktemp -d)
trap 'rm -rf -- "${work:?}"' EXIT
fail() { printf 'frontend parse check failed: %s\n' "$*" >&2; exit 1; }
limited() { bash "$limit" "$helpers" 60 5m "$@"; }
cd "$work"

# The parser corpus compares these heredocs too (tests/parser/script-elixir.lua).
cat > warned.ex <<'ELIXIR'
defmodule Warned do
  def main do
    IO.puts(:"ok")
    IO.puts('abc')
    IO.puts(not 1 in [2])
  end
end
ELIXIR
cat > unclosed.ex <<'ELIXIR'
x = [1, 2
ELIXIR
cat > rejected.ex <<'ELIXIR'
f(1 2)
ELIXIR
cat > encoding.ex <<'ELIXIR'
defmodule Encoding do
  def main, do: :"\xFF"
end
ELIXIR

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
limited elixir compare.exs "$exn" warned.ex unclosed.ex rejected.ex encoding.ex > compare.out ||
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
expect_check encoding.ex 1 \
    'error[EXN-SOURCE]: invalid syntax found on encoding.ex:2:17:' \
    '    error: invalid encoding in atom: invalid encoding starting at <<255>>'

# Source policy is separate from parser parity. Exercise both targets and
# ensure a permissive Mix build cannot bypass the next strict check.
cat > implicit.ex <<'ELIXIR'
defmodule Implicit do
  def main, do: if(System.argv() == [], do: :ok)
end
ELIXIR
cat > unless.ex <<'ELIXIR'
defmodule WithoutElse do
  def main, do: unless(System.argv() == [], do: :ok)
end
ELIXIR
cat > with.ex <<'ELIXIR'
defmodule Unmatched do
  def main do
    with [first | _] <- System.argv(), do: first
  end
end
ELIXIR
cat > explicit.ex <<'ELIXIR'
defmodule Explicit do
  def main do
    value = if System.argv() == [], do: :ok, else: nil
    with :ok <- value do
      case value do
        :ok -> :ok
        _ -> :other
      end
    else
      nil -> nil
    end
  end
end
ELIXIR
missing_else() {
    local form=$1 status=0
    shift
    HOME="$work" limited "$@" > implicit.out 2>&1 || status=$?
    if [[ $status != 1 ]] || ! grep -Fq "for \`$form\`" implicit.out ||
        ! grep -Fq 'EXN_ALLOW_MISSING_ELSE=1' implicit.out; then
        cat implicit.out >&2
        fail "missing fallback for $form, expected a source error (exit $status)"
    fi
}
missing_else if "$exn" check --native implicit.ex
grep -Fq 'implicit.ex:2:17' implicit.out || { cat implicit.out >&2; fail 'wrong if location'; }
EXN_ALLOW_MISSING_ELSE=0 missing_else if "$exn" emit-rust --actor implicit.ex --out-dir rejected
EXN_ALLOW_MISSING_ELSE=1 expect_check implicit.ex 0
missing_else unless "$exn" check --native unless.ex
EXN_ALLOW_MISSING_ELSE=1 expect_check unless.ex 0
missing_else with "$exn" check --actor with.ex
EXN_ALLOW_MISSING_ELSE=1 expect_check with.ex 0
expect_check explicit.ex 0
limited "$exn" parse implicit.ex --compare || fail 'source policy changed parser parity'

mkdir -p project/src
cat > project/mix.exs <<'ELIXIR'
defmodule Fallback.MixProject do
  use Mix.Project
  def project, do: [app: :fallback, version: "0.1.0", elixirc_paths: ["src"]]
end
ELIXIR
cat > project/src/fallback.ex <<'ELIXIR'
defmodule Fallback do
  def main do
    case System.argv() do
      [] -> :empty
      other -> other
    end
  end
end
ELIXIR
missing_else case "$exn" check --native project --diagnostics json
grep -Fq '/src/fallback.ex","line":3,"column":5' implicit.out ||
    { cat implicit.out >&2; fail 'wrong Mix source location'; }
EXN_ALLOW_MISSING_ELSE=1 expect_check project 0
missing_else case "$exn" check --native project --diagnostics json
grep -Fq '/src/fallback.ex","line":3,"column":5' implicit.out ||
    { cat implicit.out >&2; fail 'wrong cached Mix source location'; }

# An external dependency can still use ordinary Elixir.
mkdir -p root/lib
cat > root/mix.exs <<'ELIXIR'
defmodule Root.MixProject do
  use Mix.Project
  def project, do: [app: :root, version: "0.1.0", deps: [{:fallback, path: "../project"}]]
end
ELIXIR
cat > root/lib/root.ex <<'ELIXIR'
defmodule Root do
  def main, do: Fallback.main()
end
ELIXIR
expect_check root 0
mkdir root/config
cat > root/config/runtime.exs <<'ELIXIR'
import Config
if config_env() == :prod, do: :ok
ELIXIR
missing_else if "$exn" check --native root --diagnostics json
grep -Fq '/config/runtime.exs","line":2,"column":1' implicit.out ||
    { cat implicit.out >&2; fail 'wrong runtime configuration location'; }
EXN_ALLOW_MISSING_ELSE=1 expect_check root 0

for example in binary-codec event-index grapheme-clip prime-job; do
    limited "$exn" check --native "$examples/$example.ex" || fail "$example needs a fallback"
done
for example in http-loopback parallel-mandelbrot; do
    limited "$exn" check --actor "$examples/$example.ex" || fail "$example needs a fallback"
done

# exn check parses with the compiler's own parser. It names itself to the
# frontend in EXN_PARSER, which a spy elixir (EXN_ELIXIR) records, or
# "(unset)" without one; and the frontend parses with the program
# EXN_PARSER names, which a spy parser records: the file once, with token
# metadata as a single file parses, and the other files it compiles with
# columns alone.
# shellcheck disable=SC2016 # the spies' own variables stay unexpanded
printf '#!%s\nprintf "%%s\\n" "${EXN_PARSER-(unset)}" >> %q\nexec %q "$@"\n' \
    "$BASH" "$work/elixir.log" "$(command -v elixir)" > spy-elixir
printf '#!%s\nprintf "%%s\\n" "$*" >> %q\nexec %q "$@"\n' "$BASH" "$work/parser.log" "$exn" > spy-parser
chmod +x spy-elixir spy-parser
# Whether every frontend the log records was given the compiler itself.
names_compiler() {
    local name names=0
    while IFS= read -r name; do
        [[ $name -ef $exn ]] || return 1
        names=$((names + 1))
    done < "$1"
    ((names > 0))
}
# The control: an elixir started without EXN_PARSER is told apart.
env -u EXN_PARSER "$work/spy-elixir" -e ':ok' > /dev/null || fail 'the spy elixir did not run'
if names_compiler elixir.log; then
    fail "the spy elixir's control: a frontend without EXN_PARSER passed for one given the compiler"
fi
: > elixir.log
env -u EXN_PARSER EXN_ELIXIR="$work/spy-elixir" HOME="$work" bash "$limit" "$helpers" 60 5m \
    "$exn" check --native warned.ex > elixir-spied.out 2>&1 ||
    { cat elixir-spied.out >&2; fail 'exn check warned.ex failed under the spy elixir'; }
names_compiler elixir.log ||
    { cat elixir.log >&2; fail 'exn check did not give its frontend itself in EXN_PARSER'; }
EXN_PARSER="$work/spy-parser" HOME="$work" limited "$exn" check --native warned.ex > parser-spied.out 2>&1 ||
    { cat parser-spied.out >&2; fail 'exn check warned.ex failed under the spy parser'; }
cmp -s warned.ex.out parser-spied.out ||
    { diff warned.ex.out parser-spied.out >&2; fail 'exn check warned.ex reported otherwise through the spy parser'; }
if [[ $(grep -c -- --token-metadata parser.log) != 1 ]] ||
    grep -Evq '^parsed --columns( --token-metadata --require-else)? [^ ]+\.ex [^ ]+\.etf$' parser.log; then
    cat parser.log >&2
    fail 'the frontend of exn check did not parse warned.ex once, and its other files, with the program EXN_PARSER names'
fi

# The frontend on its own: EXN_PARSER names the parser, and without it the
# frontend parses with Elixir's.
cat > source.ex <<'ELIXIR'
defmodule FromSource do
  def main, do: :ok
end
ELIXIR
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

# A project's module: compiling its file parses it once, with the
# compiler's parser, which reports the warning once. Elixir expands a
# default argument in the function that declares it, tag/1, and the
# evidence counts the if/2 in it in tag/0, the function the default makes,
# from the defaults the parse recorded, reporting nothing. The same module
# compiled by Elixir's own Code.compile_file/1, which records nothing, is
# unmeasured.
cat > evidence.exs <<'EOF'
alias ExNative.Frontend.{OriginalMacroEvidence, Parser}
source = "defmodule Model do\n  def tag(value \\\\ if(Code.ensure_loaded?(Kernel), do: :\"ok\", else: :other)), do: value\nend\n"
File.write!("model.ex", source)
{{[{module, beam}], trace}, [_compiled]} =
  Code.with_diagnostics(fn -> OriginalMacroEvidence.capture(fn -> Parser.compile_file("model.ex") end) end)
{result, again} = Code.with_diagnostics(fn -> OriginalMacroEvidence.from_project(trace, module, beam, "model.ex") end)
attributed = OriginalMacroEvidence.by_function(result, module)
attributed == %{{:tag, 0} => %{{Kernel, :if, 2} => 1}} ||
  raise "the macro evidence did not count the default's if/2 in tag/0: #{inspect(result)}"
again == [] || raise "the macro evidence reported warnings again: #{inspect(again)}"
:code.purge(module)
:code.delete(module)
File.write!("plain.ex", source)
{{[{^module, plain}], plain_trace}, [_warned]} =
  Code.with_diagnostics(fn -> OriginalMacroEvidence.capture(fn -> Code.compile_file("plain.ex") end) end)
OriginalMacroEvidence.from_project(plain_trace, module, plain, "plain.ex") == :unmeasured ||
  raise "the macro evidence measured a file no parse recorded"
IO.puts("the macro evidence reads the parse's defaults and reports no warning again")
EOF
EXN_PARSER="$exn" limited elixir -r "$frontend/capture.exs" evidence.exs > evidence.out ||
    fail "macro evidence: $(cat evidence.out)"
grep -Fxq 'the macro evidence reads the parse'"'"'s defaults and reports no warning again' evidence.out ||
    fail "macro evidence: $(cat evidence.out)"

printf 'the frontend parses with the compiler'"'"'s parser: Elixir'"'"'s trees, warnings and errors, through exn check too\n'
