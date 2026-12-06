#!/usr/bin/env bash
# Compare warning output for chardata, explicit frames, and ANSI settings.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/io-warn-explicit-stacktrace/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeWarningText.main()'
expect_bytes "$stdout" $'completed\n'
[[ $(grep -c 'warning:' "$stderr") == 6 && $(grep -c '^  .*main/0$' "$stderr") == 1 ]] ||
    die 'incomplete warning reference'
cp "$stderr" "$work/warnings.beam.err" || exit

run 0 exnative emit-rust "$fixture" --native --entry NativeWarningText.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("IO.warn/2") and has("Exception.format_stacktrace_entry/1"))' \
    "$report" >/dev/null || { cat "$report" >&2; die 'incomplete warning provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stdout" $'completed\n'
diff -u "$work/warnings.beam.err" "$stderr" || die 'warning stream differs'
finish_part 'Warnings with explicit stacktrace entries matched pinned Elixir'
