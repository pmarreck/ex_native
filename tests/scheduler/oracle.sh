#!/usr/bin/env bash
# Checks the frontend's project scheduler (frontend/parallel_compiler.exs)
# against Elixir's. Each Mix project is compiled from clean four times, from
# the same sources at the same path into the same build path (a dependency
# may record either in what it compiles):
#
# - a first build with Elixir's scheduler, whose atoms atoms.exs collects
#   (it says why the builds below create them first);
# - two builds by Mix with Elixir's Kernel.ParallelCompiler and parser;
# - one with the frontend's scheduler installed in its place, parsing with
#   ExNative's parser through the compiler (EXN_PARSER).
#
# The three compared builds must write the same beams, root project's and
# dependencies', and Mix must return the same status and diagnostics from
# each (compile.exs writes them), whether the project compiles or fails to,
# as the fixtures beside this script do with a deadlock and a raise. A beam
# the same byte for byte in all three passes; any other goes to
# compare.exs, which requires the frontend's build to agree with Elixir's
# on every chunk on which Elixir's two builds agree, in the canonical forms
# it describes. Elixir's own builds are not reproducible byte for byte
# even so (the order in which the VM creates its atoms as it starts differs
# from one start to the next), which is why it builds twice: a chunk on
# which its two builds differ is reported and counted, not compared. Before
# any project, controls check that compare.exs passes clauses and map pairs
# a macro produced in another order and fails clauses whose order changes
# what runs. A project that compiles without writing a beam fails.
#
# The frontend's build is also captured as the frontend captures a
# project's compile, and its macro evidence, read from the default
# arguments the scheduler recorded as it parsed each file, must equal for
# every module the evidence from a parse of the file by Elixir's parser,
# which is how the frontend took it before (macro_evidence.exs).
#
# Every build compiles with ERL_COMPILER_OPTIONS=deterministic, without
# which Elixir writes its checker chunk with term_to_binary, whose encoding
# of a map follows when its atoms were created.
#
# Usage: oracle.sh EXN FRONTEND PROGRESS_LIMIT CLI_HELPERS PROJECT...
# EXN is the compiler, FRONTEND the frontend's sources, PROGRESS_LIMIT and
# CLI_HELPERS give each build the idle limit, and each PROJECT is a Mix
# project directory.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
# Each build runs in its project's copy, so the paths are made absolute,
# one assignment each so that set -e stops at a path that does not exist.
exn=$(realpath -e -- "$1")
frontend=$(realpath -e -- "$2")
limit=$(realpath -e -- "$3")
helpers=$(realpath -e -- "$4")
shift 4
[[ -x $exn ]] || { printf 'project scheduler check failed: %s is not executable\n' "$exn" >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf -- "${work:?}"' EXIT
fail() { printf 'project scheduler check failed: %s\n' "$*" >&2; exit 1; }

# Controls for compare.exs, which puts the clauses of each definition in
# order in the debug info, and the pairs of each map literal: clauses and
# pairs a macro produces in another order compile to the same code and
# pass, and clauses whose order changes what runs fail on the Code chunk.
mkdir "$work/control"
control() {
    local name=$1 body=$2
    # parser corpus: not compared, as only Elixir reads it: elixirc compiles the control.
    printf 'defmodule ClauseControl do\n%s\nend\n' "$body" > "$work/control/control.ex"
    # Its warnings (guard has a clause that cannot match) are expected.
    (cd "$work/control" && ERL_COMPILER_OPTIONS=deterministic elixirc --ignore-module-conflict -o "$name" control.ex) \
        > "$work/control/$name.log" 2>&1 ||
        { cat "$work/control/$name.log" >&2; fail "the control $name did not compile"; }
}
control generated '  for {k, v} <- [one: 1, two: 2, three: 3], do: def(f(unquote(k)), do: unquote(v))
  def g, do: unquote({:%{}, [], [one: 1, two: 2]})'
control reordered '  for {k, v} <- [three: 3, one: 1, two: 2], do: def(f(unquote(k)), do: unquote(v))
  def g, do: unquote({:%{}, [], [two: 2, one: 1]})'
control guard '  def f(x) when is_integer(x), do: :int
  def f(1), do: :one'
control literal '  def f(1), do: :one
  def f(x) when is_integer(x), do: :int'
echo Elixir.ClauseControl.beam > "$work/control/list.txt"
c=$work/control
elixir "$here/compare.exs" "$c/generated" "$c/generated" "$c/reordered" "$c/list.txt" > "$c/same.out" ||
    { cat "$c/same.out" >&2; fail 'compare.exs rejects clauses a macro defined in another order'; }
if elixir "$here/compare.exs" "$c/guard" "$c/guard" "$c/literal" "$c/list.txt" > "$c/swapped.out"; then
    fail 'compare.exs accepts clauses whose order changes what runs'
fi
grep -q 'chunk Code differs' "$c/swapped.out" ||
    { cat "$c/swapped.out" >&2; fail 'compare.exs did not find swapped clauses in the Code chunk'; }

projects=0 beams=0 differing=0 varied=0 evidence_modules=0 evidence_measured=0
for project in "$@"; do
    name=$(basename "$project")
    source=$work/$name
    build=$work/build-$name
    for mode in first elixir again ours; do
        rm -rf -- "${source:?}"
        cp -R -- "$project" "$source"
        chmod -R u+w -- "$source"
        # Only the frontend's build parses with ExNative's parser.
        if [[ $mode == ours ]]; then
            parser=(EXN_PARSER="$exn")
        else
            parser=(-u EXN_PARSER)
        fi
        if [[ $mode == first ]]; then
            atoms=-
        else
            atoms=$work/atoms-$name
        fi
        scheduler=elixir
        [[ $mode == ours ]] && scheduler=ours
        # A build that stops using CPU for 60 s has hung, however busy the
        # host. The backstop of wall time only ends one that keeps using
        # CPU without finishing, such as a scheduler that never stops
        # spinning, so it is far above what a large application takes on
        # a loaded host (a private Phoenix application with its
        # dependencies took over 10 minutes at a load average of 180).
        (cd "$source" && env "${parser[@]}" ERL_COMPILER_OPTIONS=deterministic MIX_BUILD_PATH="$build" \
            HOME="$work/home" MIX_HOME="$work/mix-home" \
            bash "$limit" "$helpers" 60 60m elixir "$here/compile.exs" "$scheduler" "$source" "$frontend" \
            "$atoms" "$work/$mode-$name.diagnostics") \
            > "$work/$mode-$name.out" 2> "$work/$mode-$name.err" ||
            { cat "$work/$mode-$name.out" "$work/$mode-$name.err" >&2; fail "$name: the $mode build failed"; }
        if [[ $mode == first ]]; then
            elixir "$here/atoms.exs" "$build" "$work/atoms-$name"
            rm -rf -- "${build:?}"
            continue
        fi
        mv -- "$build" "$work/build-$mode-$name"
        (cd "$work/build-$mode-$name" && find . -name '*.beam' | LC_ALL=C sort) > "$work/$mode-$name.beams"
    done
    for mode in again ours; do
        cmp -s "$work/elixir-$name.diagnostics" "$work/$mode-$name.diagnostics" ||
            { diff -u "$work/elixir-$name.diagnostics" "$work/$mode-$name.diagnostics" >&2 || true
              fail "$name: Mix returned other diagnostics from the $mode build than from the elixir build"; }
        cmp -s "$work/elixir-$name.beams" "$work/$mode-$name.beams" ||
            { diff -u "$work/elixir-$name.beams" "$work/$mode-$name.beams" >&2 || true
              fail "$name: the $mode build wrote other beams than the elixir build"; }
    done
    # The frontend's build compared the macro evidence of its modules and
    # counted them; a build that did not has compared nothing.
    counts=$(sed -n 's/^macro evidence \([0-9]*\) \([0-9]*\)$/\1 \2/p' "$work/ours-$name.out")
    [[ $counts =~ ^[0-9]+\ [0-9]+$ ]] || fail "$name: the ours build did not report its macro evidence"
    evidence_modules=$((evidence_modules + ${counts% *}))
    evidence_measured=$((evidence_measured + ${counts#* }))
    if grep -qx 'status ok' "$work/ours-$name.diagnostics" && [[ ! -s $work/ours-$name.beams ]]; then
        fail "$name: no beams were written"
    fi
    : > "$work/differ-$name.txt"
    while IFS= read -r beam; do
        beams=$((beams + 1))
        cmp -s "$work/build-elixir-$name/$beam" "$work/build-ours-$name/$beam" &&
            cmp -s "$work/build-elixir-$name/$beam" "$work/build-again-$name/$beam" && continue
        printf '%s\n' "$beam" >> "$work/differ-$name.txt"
    done < "$work/ours-$name.beams"
    if [[ -s $work/differ-$name.txt ]]; then
        elixir "$here/compare.exs" "$work/build-elixir-$name" "$work/build-again-$name" \
            "$work/build-ours-$name" "$work/differ-$name.txt" > "$work/compare-$name.out" ||
            { cat "$work/compare-$name.out" >&2; fail "$name: the frontend's build differs from Elixir's"; }
        differing=$((differing + $(wc -l < "$work/differ-$name.txt")))
        varies=$(sed -n 's/^varies \([0-9]*\).*/\1/p' "$work/compare-$name.out")
        varied=$((varied + varies))
        # Where Elixir's own builds differ, and how, for the record.
        if [[ $varies != 0 ]]; then
            printf '%s: chunks on which Elixir'"'"'s two builds differ: %s\n' \
                "$name" "$(sed -n 's/^varies [0-9]* //p' "$work/compare-$name.out")"
            grep -v '^varies ' "$work/compare-$name.out" | sed 's/^/  /'
        fi
    fi
    projects=$((projects + 1))
done
((projects > 0)) || fail 'no projects given'
((evidence_measured > 0)) || fail 'the macro evidence of no module was measured'
printf 'project scheduler: %d projects, %d beams the same as with Elixir'"'"'s scheduler and parser (%d of them chunk by chunk, the rest byte for byte), with the same diagnostics; Elixir'"'"'s own two builds differ in %d chunks\n' \
    "$projects" "$beams" "$differing" "$varied"
printf 'macro evidence: %d modules attributed from the scheduler'"'"'s parse as from a parse by Elixir'"'"'s parser, %d of them measured\n' \
    "$evidence_modules" "$evidence_measured"
