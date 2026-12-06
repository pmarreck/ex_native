#!/usr/bin/env bash
source "$2/common.sh" "$@" || exit
fixture=$fixtures/erlang-string-slice/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeErlangStringSliceReference.main()'
expect_bytes "$stderr" ''
[[ $(wc -l < "$stdout") == 36 && $(tail -n 1 "$stdout") == completed ]] ||
    die 'incomplete Erlang string slice reference'
cp "$stdout" "$work/string-slice.beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry NativeErlangStringSliceReference.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("string.slice/2") and has("string.slice/3") and has("string.next_grapheme/1"))' \
    "$report" >/dev/null || { cat "$report" >&2; die 'incomplete Erlang string slice provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/string-slice.beam.out" "$stdout" || die 'Erlang string slices differ from pinned OTP'
finish_part 'Binary and chardata string slices matched pinned OTP'
