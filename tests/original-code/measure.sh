#!/usr/bin/env bash
# Counts what native programs take from original Elixir or Erlang code, for
# decision 0010 (docs/plan_context/original-code-measure.md): reached
# functions from captured or translated library modules, reached
# definitions and expressions from standard macros, and runtime ports of
# original code.
#
# Usage: measure.sh OUT PROGRAM...
# A PROGRAM is a directory emit-rust wrote, which holds its reachability.json,
# or TARGET:PROJECT:ENTRY, which the compiler that EXN names (default exn)
# analyzes with explain-reachability.
set -uo pipefail
out=$1
shift
compiler=${EXN:-exn}
mkdir -p "$out" || exit
: > "$out/programs.jsonl"
for program in "$@"; do
    if [[ -f $program/reachability.json ]]; then
        report=$program/reachability.json
        name=${program##*/}
    else
        IFS=: read -r target project entry <<< "$program"
        [[ -n ${entry:-} ]] || { printf 'not a program to measure: %s\n' "$program" >&2; exit 1; }
        "$compiler" explain-reachability "$project" "--$target" --entry "$entry" > "$out/reach.json" 2> "$out/reach.err" || {
            cat "$out/reach.err" >&2
            printf 'cannot measure %s\n' "$entry" >&2
            exit 1
        }
        report=$out/reach.json
        name=$target:$entry
    fi
    # Require one complete report. Empty buckets and nonpositive counts
    # cannot certify a zero result or cancel evidence from another entry.
    jq -cse --arg name "$name" '
        def names: type == "array" and all(.[]; type == "string" and length > 0);
        def bucket: type == "object" and length > 0 and
            all(.[]; type == "number" and . > 0 and floor == .);
        if length != 1 then error("missing or malformed original-code evidence") else .[0] end |
        if (.entry | type == "string" and length > 0)
            and (.original | type == "object" and all(.[]; names and length > 0))
            and (.original_macro_expansions | type == "object" and all(.[]; bucket))
            and (.unmeasured_macro_functions | names)
        then {
            program: $name, entry,
            original: (.original | map_values(length)),
            macro_expansions: ([.original_macro_expansions[][]] | add // 0),
            unmeasured_macro_functions: (.unmeasured_macro_functions | length)
        }
        else error("missing or malformed original-code evidence")
        end' "$report" >> "$out/programs.jsonl" ||
        { printf 'cannot read the measure from %s\n' "$report" >&2; exit 1; }
done
jq -s '
    def total(prefix): [.[].original | to_entries[] | select(.key | startswith(prefix)) | .value] | add // 0;
    {
        programs: length,
        library_functions: total("library:"),
        injected_definitions: total("injected:"),
        adapted_adapters: total("adapted:"),
        macro_expansions: ([.[].macro_expansions] | add // 0),
        unmeasured_macro_functions: ([.[].unmeasured_macro_functions] | add // 0),
        sources: ([.[].original | to_entries[]] | group_by(.key)
            | map({source: .[0].key, functions: (map(.value) | add), programs: length})
            | sort_by(-.functions, .source))
    }' "$out/programs.jsonl" > "$out/summary.json" || exit
jq -r '
    "Original code reached by \(.programs) programs: \(.library_functions) library functions, \(.injected_definitions) injected definitions, \(.adapted_adapters) adapted adapters",
    (.sources[:15][] | "  \(.source): \(.functions) in \(.programs) programs"),
    "Macro expansions in reached functions: \(.macro_expansions) observed, \(.unmeasured_macro_functions) functions lack an expansion trace",
    "The Phoenix probe is outside this report."' "$out/summary.json" | tee "$out/report.txt"
# Check every source, including categories introduced after this gate.
jq -e '.programs > 0 and .sources == [] and .macro_expansions == 0 and
    .unmeasured_macro_functions == 0' "$out/summary.json" > /dev/null || {
    jq -r 'select(.original != {} or .macro_expansions != 0 or .unmeasured_macro_functions != 0)
        | "  \(.program) (\(.entry)): \(.macro_expansions) expansions, \(.unmeasured_macro_functions) unmeasured functions"' \
        "$out/programs.jsonl" >&2
    jq -r '.sources[] | "  \(.source): \(.functions) in \(.programs) programs"' "$out/summary.json" >&2
    printf 'expected complete zero-original-code evidence for every project program\n' >&2
    exit 1
}
