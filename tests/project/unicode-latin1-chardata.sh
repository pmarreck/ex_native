#!/usr/bin/env bash
# Encoding operands are evaluated once, in call order, before conversion.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/unicode-latin1-chardata/chardata.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
run 0 elixir -pa "$work/reference" -e 'Latin1Chardata.main()'
expect_bytes "$stderr" ''
cp "$stdout" "$work/beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry Latin1Chardata.main/0 \
    --diagnostics json --out-dir "$work/unicode-latin1-chardata"
check_json 'all(.[]; .severity != "error")'
report=$work/unicode-latin1-chardata/reachability.json
jq -e '
  .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
  (.adapters | has("unicode.characters_to_binary/3"))
' "$report" >/dev/null || { cat "$report" >&2; die 'nested Latin-1 conversion missed independent Unicode conversion'; }
build_generated unicode-latin1-chardata
run 0 env -i PATH=/unavailable "$work/unicode-latin1-chardata/target/x86_64-unknown-linux-musl/release/exnative-application"
diff -u "$work/beam.out" "$stdout" || die 'nested Latin-1 conversion differ from pinned BEAM'
expect_bytes "$stderr" ''
finish_part 'Nested and improper Latin-1 chardata conversion match pinned BEAM'
