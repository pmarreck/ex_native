#!/usr/bin/env bash
# Usage: check.sh HELPERS OPERATIONS SHORT_LIMIT SERVERS
# Checks large maps that change while something uses the map before
# (crates/exnative-cli/src/runtime/map_parts.rs).
#
# OPERATIONS changes such maps in a pseudo-random way, and prints what it sees in the
# new and in the old ones. SHORT_LIMIT is the same program, but also shares the parts of
# the smallest maps that have an index.
#
# SERVERS runs GenServers that change a map in their state for each message, and counts
# the bytes that it allocates (tests/in-place/bytes.rs). A copy of the map for each
# message makes that quadratic.
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
operations=$(realpath -e "$2") || exit
short_limit=$(realpath -e "$3") || exit
servers=$(realpath -e "$4") || exit
expected=$(realpath -e "$(dirname "$0")/operations.ex") || exit
setup large-maps

arguments=(400 1 2 3)
run 0 elixir -r "$expected" -e 'NativeMapOperations.main()' -- "${arguments[@]}"
cp "$stdout" operations.expected || exit
lines=$(wc -l <operations.expected)
(( lines == 3 * 153 )) || die "the operations printed $lines lines"
for program in "$operations" "$short_limit"; do
    run 0 "$program" "${arguments[@]}"
    diff operations.expected "$stdout" >&2 || die "$program sees other values than Elixir"
done

# Sets `bytes` to what a server allocates for a number of messages.
allocated() {
    run 0 env EXN_WORKER_THREADS=1 "$servers" "$1" "$2"
    [[ $(<"$stdout") == "$1 $2 $3 $2 "* ]] || die "unexpected result $(<"$stdout")"
    IFS= read -r line <"$stderr" || die 'byte count has no final newline'
    [[ $line =~ ^allocated\ ([0-9]+)$ ]] || die "unexpected byte count $line"
    bytes=${BASH_REMATCH[1]}
}

# The number of entries at the end is that of the messages, or at most 1,000.
for kind in add count sessions tuples; do
    case $kind in
        add | tuples) sizes=(2000 8000) ;;
        *) sizes=(1000 1000) ;;
    esac
    allocated "$kind" 2000 "${sizes[0]}"
    small=$bytes
    allocated "$kind" 8000 "${sizes[1]}"
    (( bytes <= 6 * small )) ||
        die "$kind copies its map: $small bytes for 2,000 messages, $bytes for 8,000"
    # A copy of 1,000 entries for each message is linear too, but takes over 40,000 bytes.
    (( bytes <= 8000 * 5000 )) || die "$kind allocates $((bytes / 8000)) bytes for each message"
    printf 'Server that does %s: %d bytes for 2,000 messages, %d for 8,000\n' "$kind" "$small" "$bytes"
done
printf 'Large maps: %d lines the same as with Elixir\n' "$lines"
