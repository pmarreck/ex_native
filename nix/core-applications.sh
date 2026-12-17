#!/usr/bin/env bash
# Extract the public resource fields from the pinned sources, without
# compiling Erlang or reading a .beam file. Reject unfamiliar field syntax.
set -euo pipefail
export LC_ALL=C
otp=$1
elixir=$2
field() {
  local value
  value=$(tr '\n\t' '  ' <"$1" | sed -nE "s/^.*\\{$2, *\\[([a-z0-9_, ]+)\\].*/\\1/p" | tr -d ' ')
  [[ $value =~ ^[a-z][a-z_0-9]*(,[a-z][a-z_0-9]*)*$ ]]
  printf '%s' "$value"
}
record() {
  [[ $2 =~ ^[0-9]+(\.[0-9]+)+$ && -n $3 && -n $4 ]]
  printf '%s\t%s\t%s\t%s\n' "$@" >>"$out"
}
for app in kernel stdlib; do
  source="$otp/lib/$app/src/$app.app.src"
  version=$(awk -v key="${app^^}_VSN" '$1 == key && $2 == "=" {print $3}' "$otp/lib/$app/vsn.mk")
  record "$app" "$version" "$(field "$source" registered)" "$(field "$source" modules)"
done
# generate_app.escript sorts basenames. The compiler already knows the
# Elixir.* names. The remaining modules come from Erlang and Yecc sources.
modules=$(cd "$elixir/lib/elixir/src" && printf '%s\n' *.erl *.yrl | sed -E 's/\.(erl|yrl)$//' | sort | paste -sd,)
record elixir "$(cat "$elixir/VERSION")" "$(field "$elixir/lib/elixir/src/elixir.app.src" registered)" "$modules"
