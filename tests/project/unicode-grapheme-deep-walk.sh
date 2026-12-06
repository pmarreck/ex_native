#!/usr/bin/env bash
source "$2/common.sh" "$@" || exit
fixture=$fixtures/unicode-grapheme-deep-walk/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeUnicodeGraphemeDeepWalk.main()'
expect_bytes "$stderr" ''
[[ $(wc -l < "$stdout") == 38 && $(tail -n 1 "$stdout") == completed ]] ||
    die 'incomplete deep Unicode walk reference'
cp "$stdout" "$work/unicode-deep-walk.beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry NativeUnicodeGraphemeDeepWalk.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.adapters | has("unicode_util.gc/1"))' "$report" >/dev/null ||
    { cat "$report" >&2; die 'incomplete deep walk provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/unicode-deep-walk.beam.out" "$stdout" || die 'deep Unicode walk results differ'
finish_part 'Deep Unicode grapheme walks with invalid leaves matched pinned OTP'
