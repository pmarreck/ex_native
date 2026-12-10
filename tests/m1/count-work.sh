#!/usr/bin/env bash
# Controls for count-work (tests/count-work.c), the instruction counter
# beside the helpers: the same work counts the same, twice the work in a
# child process counts twice as much, it passes on the command's exit
# status, and a counter the kernel refuses fails the run instead of going
# uncounted. Usage: count-work.sh HELPERS
set -uo pipefail
helpers=$1
source "$helpers" || exit
setup count-work
counter=$(dirname -- "$helpers")/count-work
[[ -x $counter ]] || die "no counter beside $helpers"
# A fixed list of numbers in a fixed order to sort.
awk 'BEGIN { x = 1; for (i = 0; i < 200000; i++) { x = (x * 1103515245 + 12345) % 2147483648; print x } }' \
    > numbers || exit
sort_once="sort -n $work/numbers -o /dev/null"

# count REPORT COMMAND...: the count count-work appends for COMMAND.
count() {
    local report=$1 kind value
    shift
    "$counter" "$report" "$@" || die "count-work failed for $*"
    IFS=$'\t' read -r kind value < <(tail -n 1 "$report")
    [[ $kind == instructions && $value =~ ^[1-9][0-9]*$ ]] || die "no instruction count for $*"
    printf '%s\n' "$value"
}

first=$(count same bash -c "$sort_once") || exit
second=$(count same bash -c "$sort_once") || exit
((first * 1000 <= second * 1001 && second * 1000 <= first * 1001)) ||
    die "the same work counted $first and $second instructions"
[[ $(wc -l < same) == 2 ]] || die 'count-work did not append one line per run'

# The command's own processes and the ones they start are counted.
twice=$(count twice bash -c "$sort_once; ($sort_once)") || exit
((twice * 10 >= first * 19 && twice * 10 <= first * 21)) ||
    die "twice the work, once in a child process, counted $twice instructions against $first"

status=0
"$counter" statuses bash -c 'exit 3' || status=$?
[[ $status == 3 ]] || die "count-work turned exit 3 into $status"
status=0
"$counter" statuses bash -c 'kill -TERM $$' || status=$?
[[ $status == 143 ]] || die "count-work turned a TERM signal into $status, not 143"
status=0
"$counter" statuses no-such-command 2> missing.err || status=$?
[[ $status == 127 ]] && grep -Fq 'cannot run no-such-command' missing.err ||
    die "count-work ran a missing command with status $status"

# An event the kernel does not count stands for a counter it refuses.
status=0
COUNT_WORK_EVENT=0xffff "$counter" refused true 2> refused.err || status=$?
[[ $status == 125 ]] && grep -Fq 'cannot count instructions' refused.err && [[ ! -e refused ]] ||
    { cat refused.err >&2; die "a refused counter gave status $status"; }
printf 'count-work controls passed: %s instructions for one sort, %s for two\n' "$first" "$twice"
