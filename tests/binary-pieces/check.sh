#!/usr/bin/env bash
# Usage: check.sh HELPERS OPERATIONS SHORT_PIECES SERVERS
# Checks long binaries that grow while something uses the value before
# (crates/exnative-cli/src/runtime/binary_pieces.rs).
#
# OPERATIONS edits and reads such binaries in a pseudo-random way, and prints what it
# sees in the new and in the old values. SHORT_PIECES is the same program, but also
# has the shortest binaries in pieces.
#
# SERVERS runs GenServers that add each message to a buffer in their state, and counts
# the bytes that it allocates (tests/in-place/bytes.rs). A copy of the buffer for each
# message makes that quadratic.
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
operations=$(realpath -e "$2") || exit
short_pieces=$(realpath -e "$3") || exit
servers=$(realpath -e "$4") || exit
expected=$(realpath -e "$(dirname "$0")/operations.ex") || exit
setup binary-pieces

arguments=(400 1 2 3 4)
run 0 elixir -r "$expected" -e 'NativeBinaryOperations.main()' -- "${arguments[@]}"
cp "$stdout" operations.expected || exit
lines=$(wc -l <operations.expected)
(( lines == 8 * 402 )) || die "the operations printed $lines lines"
for program in "$operations" "$short_pieces"; do
    run 0 "$program" "${arguments[@]}"
    diff operations.expected "$stdout" >&2 || die "$program sees other values than Elixir"
done

# Sets `bytes` to what a server allocates for a number of messages.
allocated() {
    run 0 env EXN_WORKER_THREADS=1 "$servers" "$1" "$2"
    [[ $(<"$stdout") == "$1 $2 "* ]] || die "unexpected result $(<"$stdout")"
    IFS= read -r line <"$stderr" || die 'byte count has no final newline'
    [[ $line =~ ^allocated\ ([0-9]+)$ ]] || die "unexpected byte count $line"
    bytes=${BASH_REMATCH[1]}
}

for kind in collect header packets tail; do
    allocated "$kind" 2000
    small=$bytes
    allocated "$kind" 8000
    (( bytes <= 6 * small )) ||
        die "$kind copies its buffer: $small bytes for 2,000 messages, $bytes for 8,000"
    printf 'Server that does %s: %d bytes for 2,000 messages, %d for 8,000\n' "$kind" "$small" "$bytes"
done
printf 'Binaries in pieces: %d lines the same as with Elixir\n' "$lines"
