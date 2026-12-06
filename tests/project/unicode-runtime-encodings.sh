#!/usr/bin/env bash
# Encoding operands are evaluated once, in call order, before conversion.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/unicode-runtime-encodings/encodings.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
run 0 elixir -pa "$work/reference" -e 'RuntimeUnicodeEncodings.main()'
expect_bytes "$stderr" ''
cp "$stdout" "$work/beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry RuntimeUnicodeEncodings.main/0 \
    --diagnostics json --out-dir "$work/unicode-runtime-encodings"
check_json 'all(.[]; .severity != "error")'
report=$work/unicode-runtime-encodings/reachability.json
jq -e '
  .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
  (.adapters | has("unicode.characters_to_binary/2") and has("unicode.characters_to_binary/3") and has("unicode.characters_to_list/2"))
' "$report" >/dev/null || { cat "$report" >&2; die 'runtime encodings missed independent Unicode conversion'; }
build_generated unicode-runtime-encodings
run 0 env -i PATH=/unavailable "$work/unicode-runtime-encodings/target/x86_64-unknown-linux-musl/release/exnative-application"
diff -u "$work/beam.out" "$stdout" || die 'runtime encodings differ from pinned BEAM'
expect_bytes "$stderr" ''
finish_part 'Runtime Unicode encoding selection and argument evaluation match pinned BEAM'
