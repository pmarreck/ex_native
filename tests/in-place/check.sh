#!/usr/bin/env bash
# Usage: check.sh HELPERS MAP_UPDATES GROWTH ALIASES RANDOM RANDOM_SOURCE
# Requires programs to change a value in place if nothing else uses it.
#
# MAP_UPDATES runs at two sizes under the counting allocator
# (tests/m8/allocations.rs). The larger size may take only a few more
# allocations, as only growth and compaction of the map allocate.
#
# GROWTH adds to values in many kinds of loops, and counts the bytes that it
# allocates (tests/in-place/bytes.rs). A copy at each step makes that quadratic.
#
# ALIASES adds to values that are still in use, which must not change.
#
# RANDOM does the same with the random programs of RANDOM_SOURCE
# (tests/in-place/random-states.lua).
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
map_updates=$(realpath -e "$2") || exit
growth=$(realpath -e "$3") || exit
aliases=$(realpath -e "$4") || exit
random=$(realpath -e "$5") || exit
random_source=$(realpath -e "$6") || exit
expected=$(realpath -e "$(dirname "$0")/growth.ex") || exit
setup in-place-updates

measurement='^actor allocations ([0-9]+) ([0-9]+) ([0-9]+)$'
declare -A allocations
for count in 1000 10000; do
    run 0 "$map_updates" "$count"
    expect_bytes "$stdout" "{$count, $((count * 2))}"$'\n0\n'
    IFS= read -r line <"$stderr" || die 'allocator measurement has no final newline'
    [[ $line =~ $measurement ]] || die "unexpected allocator measurement $line"
    allocations[$count]=${BASH_REMATCH[1]}
done
extra=$((allocations[10000] - allocations[1000]))
# 9,000 more inserts and 9,000 more deletions: copying at each update would
# add at least 18,000 allocations.
(( extra < 900 )) || die "the larger map took $extra more allocations than the smaller one"

# Sets `bytes` to what a kind of loop allocates for a number of pieces.
allocated() {
    run 0 "$growth" "$1" "$2"
    IFS= read -r line <"$stderr" || die 'byte count has no final newline'
    [[ $line =~ ^allocated\ ([0-9]+)$ ]] || die "unexpected byte count $line"
    bytes=${BASH_REMATCH[1]}
}

# Four times the pieces take about four times the bytes. A single kind of loop
# that copies takes the whole program far over six times.
allocated all 500
small=$bytes
mapfile -t kinds < <(cut -d' ' -f1 "$stdout")
(( ${#kinds[@]} >= 34 )) || die "only ${#kinds[@]} kinds of loops ran"
allocated all 2000
large=$bytes
if (( large > 6 * small )); then
    for kind in "${kinds[@]}"; do
        allocated "$kind" 500
        small=$bytes
        allocated "$kind" 2000
        (( bytes <= 6 * small )) ||
            printf '%s: %d bytes for 500 pieces, %d for 2,000\n' "$kind" "$small" "$bytes" >&2
    done
    die 'these loops copy what they add to'
fi

command=(elixir -r "$expected" -e 'NativeInPlaceGrowth.aliases()')
run 0 "${command[@]}"
cp "$stdout" aliases.expected || exit
for workers in 1 4; do
    run 0 env EXN_WORKER_THREADS="$workers" "$aliases"
    cmp aliases.expected "$stdout" || die "a value in use changed with $workers workers"
done

# OTP 28.5.0.8 loses the last of some updates of one tuple element without this
# option (https://github.com/erlang/otp/issues/12487).
command=(env "ERL_COMPILER_OPTIONS=[no_ssa_opt_update_tuple]"
    elixir -r "$random_source" -e 'NativeRandomStates.main()')
run 0 "${command[@]}"
cp "$stdout" random.expected || exit
values=$(wc -l <random.expected)
(( values >= 2000 )) || die "the random programs printed only $values lines"
run 0 "$random"
diff random.expected "$stdout" >&2 || die 'a random program has another value than with Elixir'

printf 'Random programs: %d lines the same as with Elixir\n' "$values"
printf 'In-place map updates: %d allocations for 1,000 entries, %d for 10,000\n' \
    "${allocations[1000]}" "${allocations[10000]}"
printf 'In-place growth of %d kinds of loops: %d bytes for 500 pieces, %d for 2,000\n' \
    "${#kinds[@]}" "$small" "$large"
