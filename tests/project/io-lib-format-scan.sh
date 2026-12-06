#!/usr/bin/env bash
# Compare all scanned control fields, operands, and malformed input results.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/io-lib-format-scan/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeErlangFormatScan.main()'
expect_bytes "$stderr" ''
[[ $(grep -c '^{:' "$stdout") == 23 && $(grep -c ':badarg}' "$stdout") == 7 &&
    $(tail -n 1 "$stdout") == completed ]] || die 'incomplete format scan reference'
cp "$stdout" "$work/scan.beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry NativeErlangFormatScan.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("io_lib.scan_format/2"))' "$report" >/dev/null ||
    { cat "$report" >&2; die 'incomplete Erlang format scanner provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/scan.beam.out" "$stdout" || die 'Erlang format scanner differs'
finish_part 'Erlang format instructions matched pinned OTP'
