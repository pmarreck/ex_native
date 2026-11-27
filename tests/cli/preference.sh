#!/usr/bin/env bash
# The safe/unsafe runtime preference layers: command line, EXN_PREFER, then
# the compiler's built-in default.
# Usage: preference.sh SOURCE.ex BUILT_IN (safe or default)
set -euo pipefail
source_file=$1
built_in=$2
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
export XDG_CONFIG_HOME=$work/config
export HOME=$work/home
mkdir -p "$HOME"
unset EXN_PREFER

emitted_default() {
  local out
  out=$(mktemp -d "$work/out.XXXXXX")/emitted
  exn emit-rust "$source_file" --target native "$@" --out-dir "$out" >/dev/null
  grep '^default = ' "$out/Cargo.toml" || echo 'no default features'
}
safe='default = ["safe-list-cell"]'
plain='no default features'
expect() {
  local want=$1 got
  shift
  got=$(emitted_default "$@")
  [[ $got == "$want" ]] || { printf 'expected %s, got %s for: %s\n' "$want" "$got" "$*" >&2; exit 1; }
}
fails_naming() {
  local name=$1 out
  shift
  if out=$("$@" 2>&1); then
    printf 'expected failure naming %s\n' "$name" >&2
    exit 1
  fi
  [[ $out == *"$name"* ]] || { printf 'error does not name %s: %s\n' "$name" "$out" >&2; exit 1; }
}

# Layer 4: the built-in default.
if [[ $built_in == safe ]]; then expect "$safe"; else expect "$plain"; fi
# Command line options.
expect "$safe" --prefer-safe
expect "$plain" --prefer-unsafe
expect "$plain" --prefer-default
# EXN_PREFER beats the built-in default, and the command line beats it.
EXN_PREFER=safe expect "$safe"
EXN_PREFER=unsafe expect "$plain"
EXN_PREFER=safe expect "$plain" --prefer-unsafe
EXN_PREFER=safe expect "$plain" --prefer-default
# An invalid value fails and names its source.
fails_naming EXN_PREFER env EXN_PREFER=fast exn emit-rust "$source_file" --target native --out-dir "$work/bad1"
printf 'runtime preference layers passed\n'
