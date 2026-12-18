#!/usr/bin/env bash
set -uo pipefail
coverage=$1
frontend=$2
pending=$3
keyword_report=$4
timer_report=$5
logger_report=$6
process_report=$7
shift 7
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

without_report() {
    local excluded=$1 report
    remaining=()
    for report in "${reports[@]}"; do
        [[ $report == "$excluded" ]] || remaining+=("$report")
    done
    (( ${#remaining[@]} + 1 == ${#reports[@]} )) || exit 1
}

without_report "$keyword_report"
must_reject 'not native and not pending: Keyword.size/1' "$pending" "${remaining[@]}"
without_report "$timer_report"
must_reject 'missing native comparison Stream.timer/1' "$pending" "${remaining[@]}"
without_report "$process_report"
must_reject 'not native and not pending: Process.info/1' "$pending" "${remaining[@]}"
without_report "$logger_report"
must_reject 'not native and not pending: Logger.App.stop/0' "$pending" "${remaining[@]}"

add_pending() {
    printf 'Map.put((\n' && cat "$pending" && printf '\n), "%s", "coverage control")\n' "$1"
}

# parser corpus: not compared, as only Elixir reads it: the coverage script evaluates the pending list.
add_pending 'Keyword.size/1' > stale.exs || exit
must_reject 'pending but native, remove it from pending.exs: Keyword.size/1' stale.exs "${reports[@]}"

# parser corpus: not compared, as only Elixir reads it: the coverage script evaluates the pending list.
add_pending 'Map.nonexistent/9' > unknown.exs || exit
must_reject 'pending names no exported function: Map.nonexistent/9' unknown.exs "${reports[@]}"
printf 'Native coverage controls rejected missing collection coverage, missing definitions, and stale or unknown entries\n'
