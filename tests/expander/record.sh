#!/usr/bin/env bash
# record.sh ORACLE FRONTEND TESTS OUT JOBS [PROJECT...]: records the
# Pass - for TESTS to record just the supplied projects. With TESTS
# and no PROJECT arguments, record only the programs and library.
# expander's oracle with ORACLE (tests/expander/oracle.exs) and the
# packaged frontend FRONTEND: for every program under TESTS/m0 through TESTS/m10,
# TESTS/stdlib and TESTS/expander/cases (each `.ex` and `.exs` file but
# Mix's `mix.exs`), compiled in a VM and working directory of its own, into
# OUT/programs/NAME.etf, NAME the program's path with `/` as `_`, with
# with expansion warnings in NAME.etf.warnings and checker diagnostics
# for missing require and shadowed clauses in NAME.etf.checker; for
# every program under TESTS/expander/rejects, which Elixir rejects, the
# errors it reports into OUT/rejects/NAME.etf, with the warnings it emits
# before it stops in NAME.etf.warnings, listed in OUT/rejects.txt;
# for ExNative's own standard library into OUT/stdlib.etf; and for each Mix
# project directory PROJECT, built from a writable copy into a build
# path, home and Mix home of its own, into OUT/projects/NAME.etf, NAME the
# directory's name, with OUT/projects/NAME.etf.status. Each project builds
# twice: first to collect its beams' atoms, then from a new copy that
# creates those atoms first, in order, which is the build recorded
# (oracle.exs says why). Both build under $TMPDIR/expander-projects/NAME,
# a path that is the same in every sandbox: a template module of Phoenix
# compares a hash of its templates' absolute paths in
# __mix_recompile__?/0, so the recording depends on where the project
# builds. JOBS run at a
# time. OUT/programs.txt lists the programs. A program the frontend cannot
# compile fails the run; a project that fails to compile records its
# status, as the scheduler's own fixtures do on purpose.
set -euo pipefail

jobs=$5
mkdir -p "$4"
# Each recording runs in a directory of its own, so every path is absolute.
oracle=$(realpath "$1")
frontend=$(realpath "$2")
tests=$3
if [[ $tests != - ]]; then tests=$(realpath "$tests"); fi
out=$(realpath "$4")
shift 5
projects=()
declare -A named=()
for project in "$@"; do
    project=$(realpath "$project")
    [[ -z ${named[${project##*/}]:-} ]] || { echo "two projects are named ${project##*/}" >&2; exit 1; }
    named[${project##*/}]=1
    projects+=("$project")
done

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
# A program Elixir rejects, recorded as the errors it reports.
rejected() {
    local oracle=$1 frontend=$2 tests=$3 out=$4 program=$5
    record "$oracle" reject "$frontend" "$tests" "$program" "$out/rejects/${program//\//_}.etf"
}
# Builds the project twice in a directory of its own, whose paths no
# recording may hold: the first build's beams give the atoms that the
# second, recorded, creates first.
project() {
    local oracle=$1 frontend=$2 out=$3 source=$4
    local name work status=0
    name=$(basename "$source")
    work=${TMPDIR:-/tmp}/expander-projects/$name
    if [[ -e $work ]]; then
        echo "$work exists; a project builds in a directory of its own" >&2
        return 1
    fi
    mkdir -p "$work"
    # copy, then build into $work/build: OUT and ATOMS as the oracle takes them.
    build() {
        rm -rf -- "${work:?}/src" "${work:?}/build" "${work:?}/home" "${work:?}/mix-home"
        mkdir "$work/src"
        cp -R -- "$source" "$work/src/$name"
        chmod -R u+w -- "$work/src/$name"
        (cd "$work" && MIX_BUILD_PATH="$work/build" HOME="$work/home" MIX_HOME="$work/mix-home" \
            elixir "$oracle" project "$frontend" "$work/src/$name" "$1" "$2") > "$work/oracle.log" 2>&1
    }
    build "$work/first.etf" - &&
        (cd "$work" && elixir "$oracle" atoms "$work/build" "$work/atoms") >> "$work/oracle.log" 2>&1 &&
        build "$out/projects/$name.etf" "$work/atoms" || status=$?
    if ((status != 0)); then
        echo "expander oracle failed on the project $source" >&2
        tail -n 20 "$work/oracle.log" >&2
    fi
    rm -r -- "${work:?}"
    return "$status"
}
export -f record one rejected project

if [[ $tests != - ]]; then
    mkdir -p "$out/programs"
    cd "$tests"
    # Keep both sets disjoint. The invalid fixtures belong to the same
    # rejection comparison as the expander's diagnostic cases.
    find m{0..10} stdlib expander/cases \( -name '*.ex' -o -name '*.exs' \) \
        ! -name mix.exs ! -path 'm0/invalid.ex' ! -path 'm1/fixtures/duplicate-default.ex' | LC_ALL=C sort > "$out/programs.txt"
    test -s "$out/programs.txt"
    xargs -P "$jobs" -I{} bash -c 'one "$@"' _ "$oracle" "$frontend" "$tests" "$out" {} < "$out/programs.txt"
    find expander/rejects m0/invalid.ex m1/fixtures/duplicate-default.ex -name '*.ex' | LC_ALL=C sort > "$out/rejects.txt"
    test -s "$out/rejects.txt"
    mkdir -p "$out/rejects"
    xargs -P "$jobs" -I{} bash -c 'rejected "$@"' _ "$oracle" "$frontend" "$tests" "$out" {} < "$out/rejects.txt"
    record "$oracle" stdlib "$frontend" "$out/stdlib.etf"
    echo "$(wc -l < "$out/programs.txt") programs, $(wc -l < "$out/rejects.txt") rejected programs"
elif ((${#projects[@]} == 0)); then
    echo "project-only recording requires projects" >&2
    exit 1
fi
if ((${#projects[@]} > 0)); then
    mkdir -p "$out/projects"
    printf '%s\0' "${projects[@]}" | xargs -0 -P "$jobs" -I{} bash -c 'project "$@"' _ "$oracle" "$frontend" "$out" {}
    echo "${#projects[@]} projects"
fi
