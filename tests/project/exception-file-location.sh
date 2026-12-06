#!/usr/bin/env bash
# Compare the file, line, and column prefixes used in diagnostics.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/exception-file-location/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeExceptionLocation.main()'
expect_bytes "$stderr" ''
[[ $(wc -l < "$stdout") == 14 && $(tail -n 1 "$stdout") == completed ]] ||
    die 'incomplete exception location reference'
cp "$stdout" "$work/location.beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry NativeExceptionLocation.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("Exception.format_file_line/2") and has("Exception.format_file_line/3") and
        has("Exception.format_file_line_column/3") and has("Exception.format_file_line_column/4"))' \
    "$report" >/dev/null || { cat "$report" >&2; die 'incomplete exception location provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/location.beam.out" "$stdout" || die 'exception location prefixes differ'
cp "$stdout" "$work/native.native.out" || exit
finish_part 'Exception file, line, and column prefixes matched pinned Elixir'
