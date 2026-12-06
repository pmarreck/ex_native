#!/usr/bin/env bash
# A Unicode code point crosses the chunk boundary of the Latin-1 converter.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/unicode-latin1-cutoff/cutoff.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
run 0 elixir -pa "$work/reference" -e 'Latin1Cutoff.main()'
head -n 1 "$stdout" > "$work/beam.first" || exit
expect_bytes "$work/beam.first" $'{8191, ["Ā", "tail"]}\n'
expect_bytes "$stderr" ''
cp "$stdout" "$work/beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry Latin1Cutoff.main/0 \
    --diagnostics json --out-dir "$work/latin1-cutoff"
check_json 'all(.[]; .severity != "error")'
report=$work/latin1-cutoff/reachability.json
jq -e '
  .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
  (.adapters | has("unicode.characters_to_binary/3"))
' "$report" >/dev/null || { cat "$report" >&2; die 'Latin-1 fixture did not independently lower conversion'; }
build_generated latin1-cutoff
run 0 env -i PATH=/unavailable "$work/latin1-cutoff/target/x86_64-unknown-linux-musl/release/exnative-application"
diff -u "$work/beam.out" "$stdout" || die 'Latin-1 chunk remainder differs from pinned BEAM'
expect_bytes "$stderr" ''
finish_part 'Latin-1 conversion across the binary chunk boundary matches pinned BEAM'
