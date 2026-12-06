#!/usr/bin/env bash
source "$2/common.sh" "$@" || exit
fixture=$fixtures/io-lib-character-lists/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeErlangCharacterLists.main()'
expect_bytes "$stderr" ''
[[ $(wc -l < "$stdout") == 20 && $(tail -n 1 "$stdout") == completed ]] ||
    die 'incomplete character-list reference'
cp "$stdout" "$work/character-lists.beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry NativeErlangCharacterLists.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("io_lib.char_list/1") and has("io_lib.latin1_char_list/1") and
    has("io_lib.deep_char_list/1") and has("io_lib.deep_latin1_char_list/1") and
    has("io_lib.deep_unicode_char_list/1"))' "$report" >/dev/null ||
    { cat "$report" >&2; die 'incomplete character-list provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/character-lists.beam.out" "$stdout" || die 'character lists differ from pinned OTP'
finish_part 'Flat and nested character lists matched pinned OTP'
