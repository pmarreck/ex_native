#!/usr/bin/env bash
set -euo pipefail
sources=$1
# The differential Enumerable corpus includes unmatched cases.
export EXN_ALLOW_MISSING_ELSE=1

# The source reducer decides when traversal stops. The Rust frontend
# passes the user's reducer a plain accumulator and restores :cont.
file=$sources/m6/source-enumerable-reduce.ex
for entry in main comprehension; do
  dir=protocol-$entry
  exn emit-rust "$file" --native --entry "NativeOwnReductionProbe.$entry/0" --out-dir "$dir"
  cargo build --manifest-path "$dir/Cargo.toml" --offline --frozen
  jq -e '.capabilities | has("source-enumerable-reduce")' "$dir/reachability.json"
  "$dir/target/debug/exnative-application" normal aa stop later >"$dir.out"
  "$dir/target/debug/exnative-application" error aa fail later >"$dir.err.out"
done
printf 'source\nseed\ncallback prepared\nprotocol\naa\ncallback\n2\n' >expected
diff -u expected protocol-main.out
printf 'source\nseed\ncallback prepared\nprotocol\naa\ncallback\nfail\ncallback\nreducer failed\n' >expected
diff -u expected protocol-main.err.out
printf 'prefix\nsource\nprotocol\naa\nbody:aa\n["a:aa"]\n' >expected
diff -u expected protocol-comprehension.out
printf 'prefix\nsource\nprotocol\naa\nbody:aa\nfail\nbody:fail\nbody failed\n' >expected
diff -u expected protocol-comprehension.err.out
jq -e '.capabilities|has("source-enumerable-for")' protocol-comprehension/reachability.json

exn check "$sources/m6/mixed-enumerable.ex" --native
exn emit-rust "$sources/m6/protocol-delegate.ex" --native --out-dir delegate
cargo build --manifest-path delegate/Cargo.toml --offline --frozen
while IFS='|' read -r mode result; do
  delegate/target/debug/exnative-application "$mode" >delegate.out
  printf '%b\n' "protocol\nforward\n$result" >expected
  diff -u expected delegate.out
done <<'CASES'
list|2\n4\ncleanup\n6
range|3\n2\n1\ncleanup\n6
empty|cleanup\n0
error|2\ncleanup\nreducer failed
CASES

for file in enumerable-result enumerable-transform nested-cleanup enumerable-take; do
  exn emit-rust "$sources/m6/$file.ex" --native --out-dir "$file"
  cargo build --manifest-path "$file/Cargo.toml" --offline --frozen
done
check_output() {
  local name=$1 expected=$2
  shift 2
  "$name/target/debug/exnative-application" "$@" >"$name.out"
  printf '%b' "$expected" >expected
  diff -u expected "$name.out"
}
check_output enumerable-result 'source\ninitial\n1\n2\n{:pair, 1, 2}\n' plain café
check_output enumerable-result 'source\ninitial\n2\n1\ncafé\n{:done, {:pair, 2, 1}}\n{:pair, 2, 1}\n' range café
check_output enumerable-transform 'source\nseed\nreducer\ndelegate\nacquire\n1\n2\nfinish\n{:done, {:pair, 1, 2}}\ncleanup\n{:transformed, {:pair, 1, 2}, "café"}\n' list café
check_output enumerable-transform 'source\nseed\nreducer\ndelegate\nacquire\n1\ncleanup\ncallback failed\n' callback-error café
both='source\nfirst\nboth fail\ninner cleanup\nouter cleanup\nouter failed\n'
check_output nested-cleanup "$both$both" 'both fail'
check_output enumerable-take 'argument\nsetup\ncomplete\n{:halted, {[1], 0}}\ncleanup\n[1]\n' one wide-range
for file in enumerable-branches enumerable-mixed-cleanup; do
  exn check "$sources/m6/$file.ex" --native
done
exn check "$sources/m6/scoped-enumerable.ex" --native --entry NativeScopedEnumerableEntry.main/0
exn check "$sources/m6/scoped-enumerable.ex" --native --entry NativeScopedResultEntry.main/0
# A source definition owns explicit calls to Enumerable.Range.reduce/3.
# Range syntax and Enum.reduce still use their built-in traversals.
exn emit-rust "$sources/m6/source-enumerable-range-shadow.ex" --native --out-dir shadow
cargo build --manifest-path shadow/Cargo.toml --offline --frozen
check_output shadow '[1, 2]\n2\n{:done, ["shadowed"]}\n'
jq -e '.capabilities | has("for-range") and has("enum-reduce") and (has("source-enumerable-for") | not)' shadow/reachability.json

# No other grouped operation in either module can request a helper on
# behalf of zip/1. A separate file per case also checks helper discovery.
cat >zip-Enum.ex <<'EX'
defmodule ZipOnly do
  def main, do: IO.inspect(Enum.to_list(Enum.zip([[1, 2], [:a, :b]])))
end
EX
cat >zip-Stream.ex <<'EX'
defmodule ZipOnly do
  def main, do: IO.inspect(Enum.to_list(Stream.zip([[1, 2], [:a, :b]])))
end
EX
for module in Enum Stream; do
  exn emit-rust "zip-$module.ex" --native --out-dir "zip-$module"
  cargo build --manifest-path "zip-$module/Cargo.toml" --offline --frozen
  env -i PATH=/unavailable "zip-$module/target/debug/exnative-application" >"zip-$module.out"
  printf '%s\n' '[{1, :a}, {2, :b}]' | diff -u - "zip-$module.out"
done

cat >zip-list.ex <<'EX'
defmodule ZipList do
  def source do
    IO.puts("one tuple")
    {10, 20, 30}
  end
  def main do
    IO.inspect(List.zip([[1, 2], [:a, :b]]))
    IO.inspect(List.zip([source(), [1, 2], {4, 5, 6}]))
    IO.inspect(List.zip([]))
    IO.inspect(List.zip([[1], {}]))
  end
end
EX
exn emit-rust zip-list.ex --native --out-dir zip-list
cargo build --manifest-path zip-list/Cargo.toml --offline --frozen
env -i PATH=/unavailable zip-list/target/debug/exnative-application >zip-list.out
printf '%s\n' '[{1, :a}, {2, :b}]' 'one tuple' '[{10, 1, 4}, {20, 2, 5}]' '[]' '[]' | diff -u - zip-list.out
