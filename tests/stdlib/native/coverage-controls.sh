#!/usr/bin/env bash
set -uo pipefail
coverage=$1
frontend=$2
pending=$3
keyword_report=$4
shift 4
reports=("$@")

check() {
    elixir "$coverage" "$frontend" "$@"
}

must_reject() {
    local diagnostic=$1 status=0
    shift
    check "$@" > control.log 2>&1 || status=$?
    if [[ $status != 1 ]] || ! grep -Fxq "  $diagnostic" control.log; then
        cat control.log >&2
        printf 'expected status 1 with %s, got status %d\n' "$diagnostic" "$status" >&2
        exit 1
    fi
}

check "$pending" "${reports[@]}" || exit
remaining=()
for report in "${reports[@]}"; do
    [[ $report == "$keyword_report" ]] || remaining+=("$report")
done
(( ${#remaining[@]} + 1 == ${#reports[@]} )) || exit 1
must_reject 'not native and not pending: Keyword.size/1' "$pending" "${remaining[@]}"

add_pending() {
    printf 'Map.put((\n' && cat "$pending" && printf '\n), "%s", "coverage control")\n' "$1"
}

add_pending 'Keyword.size/1' > stale.exs || exit
must_reject 'pending but native, remove it from pending.exs: Keyword.size/1' stale.exs "${reports[@]}"

add_pending 'Map.nonexistent/9' > unknown.exs || exit
must_reject 'pending names no exported function: Map.nonexistent/9' unknown.exs "${reports[@]}"
printf 'Native coverage controls rejected missing, stale and unknown entries\n'
