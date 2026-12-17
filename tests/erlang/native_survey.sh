#!/usr/bin/env bash
# Usage: bash tests/erlang/native_survey.sh EXNATIVE PROJECT JOBS >survey.tsv
# PROJECT is the source tree from native_oracle.exs. Each worker starts
# from source alone. Only a complete survey reaches standard output.
set -euo pipefail
umask 077
exnative=$1
project=$2
jobs=$3
[[ $jobs =~ ^[1-9][0-9]*$ ]] || { echo 'expected a positive job count' >&2; exit 2; }
mapfile -t entries <"$project/entries.txt"
(( ${#entries[@]} > 0 )) || { echo 'empty survey' >&2; exit 1; }
if (( jobs > ${#entries[@]} )); then jobs=${#entries[@]}; fi
mkdir -p docs/local
work=$(mktemp -d -p docs/local native-survey.XXXXXX)
echo "survey workspace: $work" >&2

check_entry() {
    local job=$1 entry=$2 status=0
    local dir="$work/project-$job" diagnostics="$work/diagnostics-$job"
    "$exnative" check "$dir" --native --entry "NativeOracle.$entry/0" --diagnostics json \
        > /dev/null 2>"$diagnostics" || status=$?
    if [[ $status == 0 ]] && jq -es 'all(.severity != "error")' "$diagnostics" >/dev/null; then
        printf '%s\tnative\t\n' "$entry"
    elif [[ $status == 1 ]] && jq -ers --arg entry "$entry" '
        map(select(.severity == "error")) | first |
        select((.code | type) == "string" and (.message | type) == "string") |
        [$entry, .code, ((.message | split("\n")[0]) + " | " + ((.path // [])[-3:] | join(" > ")))] |
        @tsv' "$diagnostics"; then
        return 0
    else
        echo "survey failed at $entry (exit $status)" >&2
        cat "$diagnostics" >&2
        return 1
    fi
}

workers=()
results=()
for ((job=0; job<jobs; job++)); do
    dir="$work/project-$job"
    mkdir "$dir"
    cp -r --no-preserve=mode,ownership "$project"/{lib,src,mix.exs} "$dir"
    results+=("$work/result-$job.tsv")
    (
        for ((i=job; i<${#entries[@]}; i+=jobs)); do
            check_entry "$job" "${entries[i]}"
        done
    ) >"$work/result-$job.tsv" &
    workers+=("$!")
done
failed=0
for pid in "${workers[@]}"; do
    wait "$pid" || failed=1
done
(( failed == 0 )) || exit 1
LC_ALL=C sort "${results[@]}" >"$work/survey.tsv"
[[ $(wc -l <"$work/survey.tsv") == "${#entries[@]}" ]]
cat "$work/survey.tsv"
