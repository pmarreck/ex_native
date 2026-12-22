#!/usr/bin/env bash
# Exercise both positive controls and dependencies below the root of a
# source compilation. The reference comparison is a sibling of that root.
set -euo pipefail
check=$1
mkdir graph
cd graph
base=/nix/store/0123456789abcdfghijklmnpqrsvwxyz-exnative
controls=("$base-generated-stock.drv" "$base-generated-safe-stock.drv")
program=$base-generated-hello.drv
runner=$base-independent-source-fixture.drv
printf '%s\n' "${controls[@]}" "$program" "$runner" "$base-project-source-oracle.drv" >closure
cat >walk <<'WALK'
set -euo pipefail
while read -r path; do
  echo "$path"
  case "$path" in
    *-generated-*stock.drv)
      if [[ $path != "$missing" ]]; then echo "$base-compiled-frontend.drv"; fi ;;
    *-project-source-oracle.drv) echo "$base-parser-oracle.drv" ;;
    "$contaminated")
      echo "$base-intermediate.drv"
      echo "$dependency" ;;
  esac
done <"$1"
WALK
export base contaminated= dependency= missing=
run() { bash "$check" closure "$PWD/walk" "${controls[@]}"; }
run
for contaminated in "$program" "$runner"; do
  for dependency in "$base-expander-recordings.drv" "$base-evaluator-recordings.drv" \
      "$base-parser-oracle.drv" "$base-parser-alias-oracle.drv" "$base-project-role-oracle.drv" \
      "$base-project-source-oracle.drv" "$base-project-source-oracle-a.drv" \
      "$base-parser-alias-join-frames.drv" "$base-compiled-frontend.drv" \
      "$base-erlang-reference-project.drv" "${base%-exnative}-elixir-1.20.drv" \
      "${base%-exnative}-erlang-28.drv"; do
    if run >out 2>err; then
      echo "accepted $dependency below $contaminated" >&2
      exit 1
    fi
    grep -Fxq "$dependency" err
  done
done
contaminated=
for missing in "${controls[@]}"; do
  if run >out 2>err; then echo "missed broken stock control $missing" >&2; exit 1; fi
done
missing=
grep -Fvx "$runner" closure >no-runners
if bash "$check" no-runners "$PWD/walk" "${controls[@]}" >out 2>err; then
  echo 'lost independent source tests' >&2
  exit 1
fi
grep -Fxq "Missing independent source test builds" err
