#!/usr/bin/env bash
# Checks exn parse (crates/exnative-cli/src/parse_command.rs), the
# command that lets anyone try ExNative's parser on a file of their own: it
# prints the parser's tree or syntax error, and its warnings, and with
# --compare reports a match with the compiler's pinned Elixir in each
# option set, both for source both parse and for source both reject with
# the same error, warnings included. The parser agrees with Elixir on every
# file at hand, so a stand-in Elixir that parses another file in place of
# the one named produces each kind of disagreement, which must be reported
# with status 1.
#
#   exn-parse.sh EXN
#
# Pinned Elixir must be on the PATH, for the stand-in.
set -uo pipefail
exn=$1
fail() {
    printf 'exn parse check failed: %s\n' "$*" >&2
    exit 1
}
elixir=$(command -v elixir) || fail 'no elixir on the PATH'
work=$(mktemp -d) || exit
trap 'rm -rf -- "$work"' EXIT

# The parser corpus compares these heredocs too (tests/parser/script-elixir.lua).
cat > "$work/valid.ex" <<'ELIXIR'
defmodule Greeter do
  def hello(name), do: "Hello, #{name}"
end
ELIXIR
cat > "$work/other.ex" <<'ELIXIR'
defmodule Other do
  def hi, do: :hi
end
ELIXIR
cat > "$work/broken.ex" <<'ELIXIR'
defmodule Broken do
  def oops(, do: 1
end
ELIXIR
cat > "$work/unclosed.ex" <<'ELIXIR'
list = [1, 2
ELIXIR
cat > "$work/warned.ex" <<'ELIXIR'
f(a, b: 1,)
ELIXIR
cat > "$work/quiet.ex" <<'ELIXIR'
f(a, b: 1)
ELIXIR

# expect STATUS PATTERN ARGUMENT...: runs exn parse with the arguments and
# requires the exit status and a line of its output matching PATTERN.
expect() {
    local want=$1 pattern=$2 status=0
    shift 2
    "$exn" parse "$@" > "$work/out" 2> "$work/err" || status=$?
    if ((status != want)) || ! grep -Eq -- "$pattern" "$work/out" "$work/err"; then
        cat "$work/out" "$work/err" >&2
        fail "exn parse $* exited $status (expected $want) or printed no line matching: $pattern"
    fi
}

expect 0 '^\{:defmodule, \[line: 1\], ' "$work/valid.ex"
expect 0 '^\{:defmodule, \[.*column: 1' --tokens "$work/valid.ex"
expect 1 ': syntax error: ' "$work/broken.ex"
version='Elixir [0-9]+\.[0-9]+\.[0-9]+'
expect 0 "matches $version \(plain options\): the same tree\$" --compare "$work/valid.ex"
expect 0 "matches $version \(tokens options\): the same tree\$" --compare --tokens "$work/valid.ex"
expect 0 "matches $version \(plain options\): both reject it with the same error: " --compare "$work/broken.ex"
expect 0 "matches $version \(tokens options\): both reject it with the same error: " --compare --tokens "$work/unclosed.ex"
# Warnings go to stderr with the file, line and column, and must be Elixir's.
expect 0 '^warning: trailing commas are not allowed inside function/macro call arguments$' "$work/warned.ex"
grep -Fxq "  $work/warned.ex:1:10" "$work/err" || fail 'a warning was printed without its place'
expect 0 "matches $version \(plain options\): the same tree, and the same 1 warning\$" --compare "$work/warned.ex"
# --compare runs the compiler's pinned Elixir, not one on the PATH.
mkdir "$work/path"
printf '#!%s\nexit 3\n' "$BASH" > "$work/path/elixir"
chmod +x "$work/path/elixir"
PATH="$work/path:$PATH" expect 0 "matches $version \(plain options\): the same tree\$" --compare "$work/valid.ex"

# The stand-in receives exn parse's arguments (-e SCRIPT -- FILE SET) and
# has pinned Elixir parse STAND_IN in place of FILE.
# shellcheck disable=SC2016 # the stand-in's own arguments stay unexpanded
printf '#!%s\nexec "%s" "$1" "$2" "$3" "$STAND_IN" "$5"\n' "$BASH" "$elixir" > "$work/stand-in"
chmod +x "$work/stand-in"
disagree() {
    local stand_in=$1
    shift
    STAND_IN=$stand_in expect 1 "$@"
}
disagree "$work/other.ex" "differs from $version \(plain options\): the trees differ at " \
    --compare --elixir "$work/stand-in" "$work/valid.ex"
grep -Eq '^  Elixir context: ' "$work/out" && grep -Eq '^  parser context: ' "$work/out" ||
    fail 'a tree difference was reported without both contexts'
disagree "$work/broken.ex" 'differs from .*: Elixir rejects the source, the parser returns a tree$' \
    --compare --elixir "$work/stand-in" "$work/valid.ex"
disagree "$work/valid.ex" 'differs from .*: Elixir parses the source, the parser reports a syntax error: ' \
    --compare --elixir "$work/stand-in" "$work/broken.ex"
disagree "$work/unclosed.ex" 'differs from .*: both reject it, with different errors at another position$' \
    --compare --tokens --elixir "$work/stand-in" "$work/broken.ex"
# The same tree in the plain options, but only the parser warns.
disagree "$work/quiet.ex" '^  but not the same warnings$' --compare --elixir "$work/stand-in" "$work/warned.ex"

# Help is status 0; failures of its own are status 2: no file, a missing
# file, no Elixir.
expect 0 '^Exit status: 0 for a tree or a match' --help
expect 2 '^usage: exn parse '
expect 2 'missing\.ex: ' "$work/missing.ex"
expect 2 'could not run .*/no-elixir' --compare --elixir "$work/no-elixir" "$work/valid.ex"
printf 'exn parse prints trees and errors and reports matches and each kind of disagreement with pinned Elixir\n'
