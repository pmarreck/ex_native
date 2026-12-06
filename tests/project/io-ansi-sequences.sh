#!/usr/bin/env bash
# Check the complete pinned zero-arity sequence exports and parameterized controls.
source "$2/common.sh" "$@" || exit
source_dir=$fixtures/io-ansi-sequences
project=$work/ansi.ex
mkdir "$work/reference" || exit
run 0 elixir "$source_dir/generate.exs" "$project" "$work/exports"
expect_bytes "$stderr" ''
cat "$source_dir/fixture.ex" >> "$project" || exit
run 0 elixirc -o "$work/reference" "$project"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'AnsiSequenceExports.main()'
expect_bytes "$stderr" ''
[[ $(tail -n 7 "$stdout") == $':function_clause\n:function_clause\n:function_clause\n:function_clause\n:function_clause\n:function_clause\ncompleted' ]] ||
    die 'incomplete ANSI sequence reference'
cp "$stdout" "$work/ansi.beam.out" || exit

run 0 exnative emit-rust "$project" --native --entry AnsiSequenceExports.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e --rawfile exports "$work/exports" '
    .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions as $functions |
      all(($exports | split("\n")[] | select(length > 0)); . as $entry | $functions | has($entry)))
    ' "$report" >/dev/null || { cat "$report" >&2; die 'incomplete ANSI sequence provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/ansi.beam.out" "$stdout" || die 'ANSI control sequences differ'
finish_part 'ANSI control sequences matched pinned Elixir'
