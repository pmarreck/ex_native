#!/usr/bin/env bash
# Run both entry points and observe the child through its monitor. A
# successful parent without the expected DOWN message is also a failure.
set -euo pipefail
readme=$1
shift
work=$(mktemp -d)
export EXN_WORKER_THREADS=2
printf '%s\n' '** (ArgumentError) bad argument' > "$work/expected.err"
# An actor program keeps the place of every error. The reports of its main
# process and of the child show that place, as Elixir does.
printf '%s\n' '** (ArgumentError) bad argument' \
    '    raise-profiles.ex:3: NativeRaiseProfiles.fail/0' > "$work/actor.err"
printf '%s\n' 'parent received: bad argument' > "$work/parent.out"
: > "$work/empty"
observe() {
    local expected=$1 report=$2 output=$3 status=0
    shift 3
    timeout --kill-after=5s 2m "$@" > "$work/stdout" 2> "$work/stderr" || status=$?
    if [[ $status != "$expected" ]]; then
        cat "$work/stderr" >&2
        echo "$profile $*: expected exit $expected, got $status" >&2
        exit 1
    fi
    # Leave out only the directory of the source file.
    sed 's|^    /[^ ]*/raise-profiles\.ex:|    raise-profiles.ex:|' "$work/stderr" > "$work/report"
    diff -u "$work/$report" "$work/report"
    diff -u "$work/$output" "$work/stdout"
}
for profile in debug release fast small; do
    [[ $1 == "$profile" ]]
    echo "Checking ArgumentError in --$profile"
    observe 1 expected.err empty "$2"
    observe 1 actor.err empty "$3"
    observe 0 actor.err parent.out "$3" child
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
