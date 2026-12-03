#!/usr/bin/env bash
set -euo pipefail

coverage=$1
stock_macros=$2
clean=$3
shift 3
reports=("$@")

check() {
    elixir "$coverage" --require-collections "$@"
}

must_reject() {
    local diagnostic=$1 status=0
    shift
    check "$@" > collection-provenance-control.log 2>&1 || status=$?
    if [[ $status != 1 ]] || ! grep -Fq "$diagnostic" collection-provenance-control.log; then
        cat collection-provenance-control.log >&2
        printf 'expected status 1 with %s, got status %d\n' "$diagnostic" "$status" >&2
        exit 1
    fi
}

replace_clean_with() {
    local replacement=$1 report replaced=0
    modified=()
    for report in "${reports[@]}"; do
        if [[ $report == "$clean" ]]; then
            modified+=("$replacement")
            ((replaced += 1))
        else
            modified+=("$report")
        fi
    done
    ((replaced == 1))
}

check "${reports[@]}"
must_reject 'reaches original macro Kernel.update_in/2' "${reports[@]}" "$stock_macros"
jq '.original["adapted:List"] = ["CoverageControl.diff/2"]' "$clean" > adapted.json
replace_clean_with adapted.json
must_reject 'reaches original definition adapted:List CoverageControl.diff/2' "${modified[@]}"

jq '.original["injected:Kernel"] = ["CoverageControl.__struct__/0"]' "$clean" > injected.json
replace_clean_with injected.json
must_reject 'reaches original definition injected:Kernel CoverageControl.__struct__/0' "${modified[@]}"

jq '.unmeasured_macro_functions = ["CoverageControl.unknown/0"]' "$clean" > unknown-origin.json
replace_clean_with unknown-origin.json
must_reject 'has unmeasured macro expressions in CoverageControl.unknown/0' "${modified[@]}"

jq 'del(.original_macro_expansions)' "$clean" > missing-origin.json
replace_clean_with missing-origin.json
must_reject 'key "original_macro_expansions" not found' "${modified[@]}"

printf 'Collection provenance controls detected stock, adapted, injected and unmeasured code\n'
