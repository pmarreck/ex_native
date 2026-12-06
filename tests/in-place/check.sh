#!/usr/bin/env bash
# Usage: check.sh HELPERS EXECUTABLE
# Runs the in-place map program at two sizes under the counting allocator
# (tests/m8/allocations.rs) and requires the extra allocations of the larger
# size to stay far below one per update: updates of a uniquely owned map
# change it in place, and only growth and compaction allocate.
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
executable=$(realpath -e "$2") || exit
setup in-place-updates
test_timeout=300s

measurement='^actor allocations ([0-9]+) ([0-9]+) ([0-9]+)$'
declare -A allocations
for count in 1000 10000; do
    run 0 "$executable" "$count"
    expect_bytes "$stdout" "{$count, $((count * 2))}"$'\n0\n'
    IFS= read -r line <"$stderr" || die 'allocator measurement has no final newline'
    [[ $line =~ $measurement ]] || die "unexpected allocator measurement $line"
    allocations[$count]=${BASH_REMATCH[1]}
done
extra=$((allocations[10000] - allocations[1000]))
# 9,000 more inserts and 9,000 more deletions: copying at each update would
# add at least 18,000 allocations.
(( extra < 900 )) || die "the larger map took $extra more allocations than the smaller one"
printf 'In-place map updates: %d allocations for 1,000 entries, %d for 10,000\n' \
    "${allocations[1000]}" "${allocations[10000]}"
