#!/usr/bin/env bash
source "$2/common.sh" "$@" || exit
fixture=$fixtures/unicode-recursive-empty/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeUnicodeRecursiveEmpty.main()'
expect_bytes "$stderr" ''
[[ $(wc -l < "$stdout") == 10 && $(tail -n 1 "$stdout") == completed ]] ||
    die 'incomplete Unicode empty-pattern reference'
cp "$stdout" "$work/unicode-empty.beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry NativeUnicodeRecursiveEmpty.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.adapters | has("unicode_util.gc/1"))' "$report" >/dev/null ||
    { cat "$report" >&2; die 'incomplete empty-pattern provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/unicode-empty.beam.out" "$stdout" || die 'Unicode empty-pattern matching differs'
finish_part 'Empty-pattern matching on Unicode results matched pinned OTP'
