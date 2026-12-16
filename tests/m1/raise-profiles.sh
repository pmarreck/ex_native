#!/usr/bin/env bash
# Run both entry points and observe the child through its monitor. A
# successful parent without the expected DOWN message is also a failure.
set -euo pipefail
readme=$1
shift
work=$(mktemp -d)
export EXN_WORKER_THREADS=2
printf '%s\n' '** (ArgumentError) bad argument' > "$work/expected.err"
printf '%s\n' 'parent received: bad argument' > "$work/parent.out"
: > "$work/empty"
observe() {
    local expected=$1 output=$2 status=0
    shift 2
    timeout --kill-after=5s 2m "$@" > "$work/stdout" 2> "$work/stderr" || status=$?
    if [[ $status != "$expected" ]]; then
        cat "$work/stderr" >&2
        echo "$profile $*: expected exit $expected, got $status" >&2
        exit 1
    fi
    diff -u "$work/expected.err" "$work/stderr"
    diff -u "$work/$output" "$work/stdout"
}
for profile in debug release fast small; do
    [[ $1 == "$profile" ]]
    echo "Checking ArgumentError in --$profile"
    observe 1 empty "$2"
    observe 1 empty "$3"
    observe 0 parent.out "$3" child
    shift 3
done
[[ $# == 0 ]]
# Keep the exact bytes users see in sync with the example.
# Match the Markdown fences literally.
# shellcheck disable=SC2016
awk '
    /^### / { section = $0 == "### Uncaught exceptions" }
    section && /^```text$/ { example = 1; next }
    /^```$/ { example = 0 }
    section && example { print }
' "$readme" > "$work/documented.err"
diff -u "$work/expected.err" "$work/documented.err"
