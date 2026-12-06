#!/usr/bin/env bash
# Compare named and anonymous MFA spelling, including inspected arguments.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/exception-format-mfa/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeExceptionFormatMfa.main()'
expect_bytes "$stderr" ''
[[ $(wc -l < "$stdout") == 21 && $(tail -n 3 "$stdout") == $':function_clause\n:function_clause\ncompleted' ]] ||
    die 'incomplete MFA formatting reference'
cp "$stdout" "$work/mfa.beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry NativeExceptionFormatMfa.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("Exception.format_mfa/3"))' \
    "$report" >/dev/null || { cat "$report" >&2; die 'incomplete MFA formatting provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/mfa.beam.out" "$stdout" || die 'MFA formatting differs'
cp "$stdout" "$work/native.native.out" || exit
finish_part 'Exception MFA formatting matched pinned Elixir'
