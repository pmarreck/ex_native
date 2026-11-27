#!/usr/bin/env bash
# Differential check of the Erlang translator: translated OTP and fixture
# modules must agree with the originals on every call, and a deliberately
# changed translation must be caught.
set -uo pipefail
# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
fixtures=$2
frontend=$3
setup erlang-translation
test_timeout=600s
modules=(translation_basics translation_effects lists string base64 proplists orddict queue sets gb_trees calendar uri_string)

mkdir ebin || exit
run 0 erlc +debug_info -o ebin "$fixtures/translation_basics.erl" "$fixtures/translation_effects.erl"
run 0 elixir "$fixtures/oracle.exs" "$frontend" ebin
cp "$stdout" oracle.out || exit
grep -Eq "^total: ${#modules[@]} modules, [0-9]+ calls, 0 differences, 0 failures$" oracle.out ||
    { cat oracle.out >&2; die 'translated modules differ from their originals'; }
for module in "${modules[@]}"; do
    grep -Eq "^module $module: [0-9]+ definitions, [0-9]+ calls, [0-9]+ returned, 0 differences$" oracle.out ||
        { cat oracle.out >&2; die "module $module was not compared"; }
done
calls=$(sed -nE 's/^total: [0-9]+ modules, ([0-9]+) calls.*/\1/p' oracle.out)
(( calls >= 1600 )) || die "expected at least 1600 oracle calls, ran $calls"

# Erlang definitions of built-in functions agree with the BIFs.
run 0 elixir "$fixtures/shims.exs" "$frontend"
grep -Eq '^shims: [0-9]{4,} calls, 0 differences$' "$stdout" || { cat "$stdout" >&2; die 'shims differ from the built-in functions'; }
run 0 elixir "$fixtures/shims.exs" "$frontend" --control
grep -Eq '^shims: [0-9]+ calls, [1-9][0-9]* differences$' "$stdout" || { cat "$stdout" >&2; die 'the shim control mutation went undetected'; }

run 0 elixir "$fixtures/oracle.exs" "$frontend" ebin --control
grep -Eq '^total: 1 modules, [0-9]+ calls, [1-9][0-9]* differences, 0 failures$' "$stdout" ||
    { cat "$stdout" >&2; die 'the control mutation went undetected'; }
echo "Erlang translation agreed with OTP on $calls calls, and the control mutation was detected"
