#!/usr/bin/env bash
# Compare template terms and errors independently of warning presentation.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/logger-formatter-template-parser/fixture.ex
mkdir "$work/reference" || exit
# parser corpus: not compared, as only Elixir reads it: elixirc compiles the reference.
sed 's/ExNative.Native.LoggerFormatPattern.parse/Logger.Formatter.compile/g' "$fixture" > "$work/reference.ex" || exit
run 0 elixirc -o "$work/reference" "$work/reference.ex"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeLoggerTemplateParser.main()'
[[ $(wc -l < "$stdout") == 25 && $(tail -n 2 "$stdout") == $'[:levelpad]\ncompleted' ]] ||
    die 'incomplete template reference'
[[ $(grep -Fc '$levelpad in Logger message format is deprecated' "$stderr") == 1 ]] ||
    die 'missing pinned levelpad warning'
cp "$stdout" "$work/parser.beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry NativeLoggerTemplateParser.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("ExNative.Native.LoggerFormatPattern.parse/1"))' "$report" >/dev/null ||
    { cat "$report" >&2; die 'incomplete Logger template parser provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/parser.beam.out" "$stdout" || die 'Logger template construction differs'
finish_part 'The Logger template parser matched pinned Elixir values and errors'
