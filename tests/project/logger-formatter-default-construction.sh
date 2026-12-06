#!/usr/bin/env bash
# Compare public default construction and the live ANSI callback.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/logger-formatter-default-construction/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeLoggerDefaultFormatter.main()'
expect_bytes "$stderr" ''
[[ $(wc -l < "$stdout") == 8 && $(tail -n 1 "$stdout") == completed ]] ||
    die 'incomplete default Logger formatter reference'
cp "$stdout" "$work/default.beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry NativeLoggerDefaultFormatter.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("Logger.Formatter.new/0") and has("IO.ANSI.enabled?/0"))' \
    "$report" >/dev/null || { cat "$report" >&2; die 'incomplete default Logger formatter provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/default.beam.out" "$stdout" || die 'default Logger formatter options differ'
finish_part 'Default Logger formatter construction matched pinned Elixir'
