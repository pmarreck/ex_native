#!/usr/bin/env bash
source "$2/common.sh" "$@" || exit
fixture=$fixtures/unicode-grapheme-invalid-leaves/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeUnicodeGraphemeInvalidLeaves.main()'
expect_bytes "$stderr" ''
[[ $(wc -l < "$stdout") == 13 && $(tail -n 1 "$stdout") == completed ]] ||
    die 'incomplete Unicode invalid-leaf reference'
cp "$stdout" "$work/unicode-invalid.beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry NativeUnicodeGraphemeInvalidLeaves.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.adapters | has("unicode_util.gc/1"))' "$report" >/dev/null ||
    { cat "$report" >&2; die 'incomplete invalid-leaf provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/unicode-invalid.beam.out" "$stdout" || die 'Unicode invalid-leaf results differ'
finish_part 'Invalid leaves in Unicode grapheme calls matched pinned OTP'
