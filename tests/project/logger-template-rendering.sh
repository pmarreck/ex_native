#!/usr/bin/env bash
source "$2/common.sh" "$@" || exit
fixture=$fixtures/logger-template-rendering/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeLoggerTemplateRendering.main()'
expect_bytes "$stderr" ''
[[ $(wc -l < "$stdout") == 28 && $(tail -n 2 "$stdout") == $'service=NativeLoggerTemplateRendering active=false label=🧪 count=4 end\ncompleted' ]] ||
    die 'incomplete Logger template rendering reference'
cp "$stdout" "$work/template.beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry NativeLoggerTemplateRendering.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("Logger.Formatter.format/5")) and
    (.adapters | has("exnative_bif.string_chars_if_defined/1"))' "$report" >/dev/null ||
    { cat "$report" >&2; die 'incomplete Logger template rendering provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/template.beam.out" "$stdout" || die 'Logger template rendering differs'
finish_part 'Logger template rendering matched pinned Elixir terms and bytes'
