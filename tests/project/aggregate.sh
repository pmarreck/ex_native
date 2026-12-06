#!/usr/bin/env bash
# The project-loading check: what the programs its parts emitted
# (tests/project/*.sh) take from original Elixir or Erlang code, the measure
# for decision 0010 (docs/plan_context/original-code-measure.md), and the
# outputs they compared with BEAM. It reads the reachability report of
# every program each part emitted, so a new fixture is measured without
# being listed here.
# Usage: aggregate.sh OUT MEASURE PART_OUTPUT...
set -uo pipefail
shopt -s nullglob
out=$1
measure=$2
shift 2
programs=()
mkdir -p "$out/native-output" || exit
for part in "$@"; do
    for program in "$part"/programs/*/; do
        [[ -d $program ]] && programs+=("${program%/}")
    done
    outputs=("$part"/*.native.out)
    if (( ${#outputs[@]} )); then
        name=${part##*/}
        destination="$out/native-output/${name#*-exnative-project-loading-}"
        mkdir -- "$destination" || exit
        cp -- "${outputs[@]}" "$destination/" || exit
    fi
done
(( ${#programs[@]} >= 20 )) ||
    { printf 'expected at least 20 emitted programs to measure, found %d\n' "${#programs[@]}" >&2; exit 1; }
bash "$measure" "$out/original-code" "${programs[@]}" || exit
printf 'Mix project modules, transitive dependencies, macros, configuration, invalidation and diagnostics passed\n'
