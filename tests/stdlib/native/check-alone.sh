#!/usr/bin/env bash
# Checks each module of SOURCE as a program of its own, so that no other
# call can load the helper that it needs, with each COMPILER and for both
# targets.
# Usage: check-alone.sh SOURCE COUNT COMPILER...
set -euo pipefail
source=$1 expected=$2
shift 2
# parser corpus: not compared, these are the modules of SOURCE, which the corpus reads whole.
awk '/^defmodule /{number++; name=$2} number{print >("alone-" number ".ex")}
  /^defmodule /{print name >"alone.modules"}' "$source"
mapfile -t modules <alone.modules
number=${#modules[@]}
test "$number" = "$expected"

check() {
  if ! "$1" check "alone-$3.ex" "--$2" --entry "$5.main/0" >"alone-$3-$2-$4.log" 2>&1; then
    echo "$1, $2, $5:" >&2
    cat "alone-$3-$2-$4.log" >&2
    return 1
  fi
}
export -f check
index=0
for compiler in "$@"; do
  index=$((index + 1))
  for target in native actor; do
    for ((line = 1; line <= number; line++)); do
      printf '%s\0' "$compiler" "$target" "$line" "$index" "${modules[line - 1]}"
    done
  done
done | xargs -0 -n 5 -P "${NIX_BUILD_CORES:-4}" bash -c 'check "$@"' _
