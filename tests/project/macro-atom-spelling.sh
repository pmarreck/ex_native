#!/usr/bin/env bash
# Compare every source context for lexical atom spelling.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/macro-atom-spelling/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeMacroAtomSpelling.main()'
expect_bytes "$stderr" ''
[[ $(tail -n 3 "$stdout") == $':function_clause\n:function_clause\ncompleted' ]] ||
    die 'incomplete atom spelling reference'
cp "$stdout" "$work/spelling.beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry NativeMacroAtomSpelling.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("Macro.inspect_atom/2"))' \
    "$report" >/dev/null || { cat "$report" >&2; die 'incomplete atom spelling provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/spelling.beam.out" "$stdout" || die 'source atom spelling differs'
cp "$stdout" "$work/native.native.out" || exit
finish_part 'Macro atom spelling matched pinned Elixir'
