#!/usr/bin/env bash
# All actor-only calls in the source survey. The native comparison already
# verifies the input file against the pinned generator, including these calls.
set -euo pipefail
export HOME=$PWD MIX_ENV=dev
mkdir -p project/{lib,src} "$out"
cp "$1" project/mix.exs
cp "$2" project/src/translation_effects.erl

# Run one task at a time in a fresh mailbox. In particular pick/2 leaves
# unmatched {n, N} messages that would affect the next selective receive.
awk '
  BEGIN {
    expected["drain__1"] = 3
    expected["echo__1"] = 3
    expected["flush_first__1"] = 2
    expected["mailbox__1"] = 3
    expected["pick__2"] = 8
    print "defmodule ActorOracle do"
  }
  /^\[/ {
    key = substr($0, length("[translation_effects__") + 1)
    sub(/\]$/, "", key)
    selected = key in expected
    next
  }
  selected {
    name = key
    sub(/__[0-9]+$/, "", name)
    if (index($0, ":translation_effects." name "(") != 1) exit 1
    ++seen[key]
    id = key "_" seen[key]
    if (seen[key] == 1) {
      print id > "controls"
      print "translation_effects__" key > "entries.txt"
    }
    calls[++count] = id
    print "  def " id "(), do: " $0
  }
  END {
    for (key in expected) if (seen[key] != expected[key]) {
      print "wrong actor call count for " key > "/dev/stderr"
      exit 1
    }
    print "  def main do"
    for (i = 1; i <= count; ++i) {
      print "    IO.inspect(Task.await(Task.async(fn -> " calls[i] "() end)))"
    }
    print "  end"
    print "end"
  }
' "$3" >project/lib/actor_oracle.ex

case $4 in
  oracle)
    (cd project && mix compile)
    (cd project && mix run --no-start --no-compile -e 'ActorOracle.main()') >reference
    # The calls have deterministic outputs. Vary ExNative scheduler counts
    # against one isolated reference run.
    for n in 1 2 4; do cp reference "$out/$n"; done
    ;;
  rust)
    while read -r entry; do
      if exn check project --native --entry "ActorOracle.$entry/0" >stdout 2>stderr; then
        echo "unexpected native acceptance of $entry" >&2
        exit 1
      fi
      grep -F 'error[EXN-TARGET]:' stderr
    done <controls
    exn emit-rust project --actor --entry ActorOracle.main/0 --out-dir actor
    jq -e '.original == {} and .original_macro_expansions == {} and
      .unmeasured_macro_functions == []' actor/reachability.json
    build_independent_program actor
    for n in 1 2 4; do
      env -i PATH=/unavailable EXN_WORKER_THREADS=$n actor/target/debug/exnative-application >"$out/$n"
    done
    ;;
  *) exit 2 ;;
esac
test "$(wc -l <controls)" = 5
cp entries.txt "$out/entries.txt"
for n in 1 2 4; do test "$(wc -l <"$out/$n")" = 19; done
