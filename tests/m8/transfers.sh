#!/usr/bin/env bash
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
executable=$(realpath -e "$2") || exit
profile=$3
setup actor-transfers
test_env+=(EXN_WORKER_THREADS=1 RUST_MIN_STACK=262144)
test_timeout=900s
ulimit -Ss 256 || die 'could not set stack limit'
ulimit -Sv 65536 || die 'could not set address space limit'

measurement='^actor allocations ([0-9]+) ([0-9]+) ([0-9]+)$'
baseline_peak=
baseline_live=
for count in 0 100000 10000000; do
    run 0 "$executable" "$count"
    printf -v result '%d\ncleanup\n' "$((count * (count + 1) / 2))"
    expect_bytes "$stdout" "$result"
    IFS= read -r line <"$stderr" || die 'allocator measurement has no final newline'
    expect_bytes "$stderr" "$line"$'\n'
    [[ $line =~ $measurement ]] || die "unexpected allocator measurement $line"
    allocations=${BASH_REMATCH[1]}
    peak=${BASH_REMATCH[2]}
    live=${BASH_REMATCH[3]}
    (( allocations > 0 && peak > 0 && peak >= live )) || die "invalid allocator counts $line"
    if [[ -z $baseline_peak ]]; then
        baseline_peak=$peak
        baseline_live=$live
    else
        (( peak <= baseline_peak + 8192 && live == baseline_live )) ||
            die "allocation baseline exceeded for $count round trips ($line)"
    fi
    printf '%s %s round trips: %s allocations, %s bytes peak and %s remaining\n' \
        "$profile" "$count" "$allocations" "$peak" "$live"
done
