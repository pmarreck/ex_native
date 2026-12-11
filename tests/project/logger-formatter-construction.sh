#!/usr/bin/env bash
# Compare the constructor's settings and defaulting behavior with Logger.Formatter.new/1.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/logger-formatter-construction/fixture.ex
mkdir "$work/reference" || exit
# parser corpus: not compared, as only Elixir reads it: elixirc compiles the reference.
sed 's/ExNative.Native.LoggerFormatterConfiguration.build/Logger.Formatter.new/g' "$fixture" > "$work/reference.ex" || exit
run 0 elixirc -o "$work/reference" "$work/reference.ex"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeLoggerFormatterConfiguration.main()'
expect_bytes "$stderr" ''
[[ $(wc -l < "$stdout") == 14 && $(tail -n 1 "$stdout") == completed ]] ||
    die 'incomplete Logger constructor reference'
cp "$stdout" "$work/options.beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry NativeLoggerFormatterConfiguration.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("ExNative.Native.LoggerFormatterConfiguration.build/1"))' \
    "$report" >/dev/null || { cat "$report" >&2; die 'incomplete Logger constructor provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/options.beam.out" "$stdout" || die 'Logger constructor settings differ'
finish_part 'Logger formatter construction and options matched pinned Elixir'
