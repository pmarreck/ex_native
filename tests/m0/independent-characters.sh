#!/usr/bin/env bash
set -euo pipefail
cp "$1/independent-impl.ex" .
ryu=$2

# The argument to List.Chars has a side effect. Each branch must print
# "choose" once even though the compiler selects between two callbacks.
cat >characters.expected <<'OUT'
nested
~c"nested"
sample
nil
{Nested.Sample, String.Chars, String.Chars.Nested.Sample, [Nested.Sample]}
true
true
true
true
true
true
true
true
true
choose
OUT

cat >missing-characters.ex <<'EX'
defmodule Missing.Chars do
  defstruct []
end

defmodule Missing.Entry do
  def main, do: IO.inspect(to_charlist(%Missing.Chars{}))
end
EX

for target in native actor; do
  dir="characters-$target"
  exn explain-reachability independent-impl.ex "--$target" >"$dir.json"
  # The explicit atom equal to Nested.Sample adds no module reference.
  jq -e '.source_aliases |
    (map(select(.role == "definition").atom) | sort ==
      ["Elixir.Inspect.Nested.Sample", "Elixir.List.Chars.Nested.Sample", "Elixir.Nested.Entry",
       "Elixir.Nested.Sample", "Elixir.String.Chars.Nested.Sample"]) and
    (map(select(.role == "behaviour").atom) | sort ==
      ["Elixir.Inspect", "Elixir.List.Chars", "Elixir.String.Chars"]) and
    (map(select(.atom == "Elixir.Nested.Sample").role) | sort == ["call", "definition", "struct"]) and
    any(.atom == "Elixir.Nested.Sample" and .confirmed_struct) and
    any(.atom == "Elixir.Nested.Sample" and .confirmed_call)' "$dir.json"
  exn emit-rust independent-impl.ex "--$target" --out-dir "$dir"
  RUSTFLAGS="-L native=$ryu" cargo build --manifest-path "$dir/Cargo.toml" --offline --frozen
  program="$dir/target/debug/exnative-application"
  env -i PATH=/unavailable "$program" >"$dir.out"
  { cat characters.expected; echo '~c"nested"'; } | diff -u - "$dir.out"
  env -i PATH=/unavailable "$program" binary >"$dir.other"
  { cat characters.expected; echo '~c"binary"'; } | diff -u - "$dir.other"
  if exn check missing-characters.ex "--$target" >stdout 2>stderr; then
    echo "$target accepted a struct without a List.Chars implementation" >&2
    exit 1
  fi
  grep -F 'error[EXN-PROTOCOL]: no native List.Chars implementation for Missing.Chars' stderr
done
