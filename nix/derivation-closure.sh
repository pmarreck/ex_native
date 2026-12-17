#!/usr/bin/env bash
# List derivations, including the roots, without realizing their outputs.
# Nix supplies the .drv files as build inputs through their string contexts.
set -euo pipefail
export LC_ALL=C
work=$(mktemp -d)
sort -u "$1" > "$work/closure"
cp "$work/closure" "$work/frontier"
while test -s "$work/frontier"; do
  # grep returns 1 for leaves. Treat read errors as failures.
  xargs sh -c '
    grep -ohE '\''/nix/store/[0-9a-z]{32}-[-a-zA-Z0-9+._?=]+\.drv'\'' "$@" || test "$?" -eq 1
  ' sh < "$work/frontier" | sort -u > "$work/found"
  comm -13 "$work/closure" "$work/found" > "$work/frontier"
  sort -u -o "$work/closure" "$work/closure" "$work/frontier"
done
cat "$work/closure"
