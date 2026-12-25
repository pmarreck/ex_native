#!/usr/bin/env bash
# Copy standard OTP header sources from the pinned Erlang/OTP source tree
# and generate a Rust lookup table without compiling Erlang or referencing
# the store at runtime.
set -euo pipefail
export LC_ALL=C
otp=$1
xml_records=$2
mkdir -p "$out"
{
  printf 'pub(super) const OTP_HEADERS: &[(&str, &str)] = &[\n'
  for app in kernel stdlib public_key ssl; do
    dir="$otp/lib/$app/include"
    [ -d "$dir" ] || continue
    mkdir -p "$out/$app/include"
    for file in "$dir"/*.hrl; do
      [ -f "$file" ] || continue
      base="$(basename "$file")"
      cp "$file" "$out/$app/include/$base"
      rel="$app/include/$base"
      printf '    ("%s", include_str!(concat!(env!("EXN_OTP_HEADERS"), "/%s"))),\n' \
        "$rel" "$rel"
    done
  done
  # Only the public XML record layouts belong in the header table.
  mkdir -p "$out/xmerl/include"
  cp "$xml_records" "$out/xmerl/include/xmerl.hrl"
  printf '    ("xmerl/include/xmerl.hrl", include_str!(concat!(env!("EXN_OTP_HEADERS"), "/xmerl/include/xmerl.hrl"))),\n'
  printf '];\n'
} >"$out/headers.rs"
