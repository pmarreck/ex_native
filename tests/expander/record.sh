#!/usr/bin/env bash
# record.sh ORACLE FRONTEND TESTS OUT JOBS: records the expander's oracle
# with ORACLE (tests/expander/oracle.exs) and the packaged frontend
# FRONTEND: for every program under TESTS/m2, TESTS/m5 and TESTS/stdlib
# (each `.ex` and `.exs` file but Mix's `mix.exs`), compiled in a VM and
# working directory of its own, into OUT/programs/NAME.etf, NAME the
# program's path with `/` as `_`, and for ExNative's own standard library
# into OUT/stdlib.etf, JOBS at a time. OUT/programs.txt lists the
# programs. A program the frontend cannot compile fails the run.
set -euo pipefail

jobs=$5
mkdir -p "$4/programs"
# Each recording runs in a directory of its own, so every path is absolute.
oracle=$(realpath "$1")
frontend=$(realpath "$2")
tests=$(realpath "$3")
out=$(realpath "$4")

# Runs the oracle with its arguments in a new working directory, which it
# removes after; on failure, shows the end of the oracle's output.
record() {
    local work status=0
    work=$(mktemp -d)
    (cd "$work" && elixir "$@") > "$work/oracle.log" 2>&1 || status=$?
    if ((status != 0)); then
        echo "expander oracle failed: $*" >&2
        tail -n 20 "$work/oracle.log" >&2
    fi
    rm -r -- "${work:?}"
    return "$status"
}
one() {
    local oracle=$1 frontend=$2 tests=$3 out=$4 program=$5
    record "$oracle" program "$frontend" "$tests" "$program" "$out/programs/${program//\//_}.etf"
}
export -f record one

cd "$tests"
find m2 m5 stdlib \( -name '*.ex' -o -name '*.exs' \) ! -name mix.exs | LC_ALL=C sort > "$out/programs.txt"
test -s "$out/programs.txt"
xargs -P "$jobs" -I{} bash -c 'one "$@"' _ "$oracle" "$frontend" "$tests" "$out" {} < "$out/programs.txt"
record "$oracle" stdlib "$frontend" "$out/stdlib.etf"
echo "$(wc -l < "$out/programs.txt") programs"
