#!/usr/bin/env bash
# Compare every Unicode code point plus invalid term boundaries with pinned OTP.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/io-lib-printable-lists/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativePrintableLists.main()'
expect_bytes "$stderr" ''
[[ $(wc -l < "$stdout") == 25 && $(tail -n 1 "$stdout") == completed ]] ||
    die 'incomplete printable-list reference'
cp "$stdout" "$work/printable.beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry NativePrintableLists.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("io_lib.printable_unicode_list/1") and has("io_lib.printable_latin1_list/1"))' \
    "$report" >/dev/null || { cat "$report" >&2; die 'incomplete printable-list provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/printable.beam.out" "$stdout" || die 'printable lists differ from pinned OTP'
finish_part 'Unicode and Latin-1 printable lists matched pinned OTP'
