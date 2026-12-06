#!/usr/bin/env bash
# Compare stacktrace text for explicit entries with source and application metadata.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/exception-explicit-stacktrace/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeExplicitStacktrace.main()'
expect_bytes "$stderr" ''
[[ $(wc -l < "$stdout") == 12 && $(tail -n 1 "$stdout") == completed ]] ||
    die 'incomplete explicit stacktrace reference'
cp "$stdout" "$work/stacktrace.beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry NativeExplicitStacktrace.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("Exception.format_stacktrace/1") and has("Exception.format_stacktrace_entry/1")
      and has("Exception.format_mfa/3") and has("Exception.format_fa/2"))' "$report" >/dev/null ||
    { cat "$report" >&2; die 'incomplete explicit stacktrace provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/stacktrace.beam.out" "$stdout" || die 'explicit stacktrace text differs'
cp "$stdout" "$work/native.native.out" || exit
finish_part 'Explicit exception stacktrace text matched pinned Elixir'
