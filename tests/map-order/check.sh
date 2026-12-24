#!/usr/bin/env bash
# Usage: check.sh HELPERS PROGRAM
# Checks that equal maps look the same however they were made
# (docs/decisions/0006-map-hashing.md). PROGRAM is equal.ex, which compares pairs of
# equal maps in five ways. Elixir has to say true for all of them, and so does PROGRAM.
set -uo pipefail

# shellcheck source=tests/cli-helpers.sh
source "$1" || exit
program=$(realpath -e "$2") || exit
source=$(realpath -e "$(dirname "$0")/equal.ex") || exit
setup map-order

run 0 elixir -r "$source" -e 'EqualMaps.main()'
cp "$stdout" expected || exit
lines=$(grep -c ' true true true true true$' expected)
(( lines == 29 && lines == $(wc -l <expected) )) ||
    die "Elixir sees a difference in equal maps, or not 29 lines"
run 0 "$program"
diff expected "$stdout" >&2 || die 'equal maps look different'
printf 'Equal maps: %d lines look the same\n' "$lines"
