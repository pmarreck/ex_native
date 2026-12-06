#!/usr/bin/env bash
# Dispatch among already compiled public definitions with left-to-right evaluation.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/dynamic-module-apply/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''

for choice in upper lower private absent; do
    run 0 elixir -pa "$work/reference" -e 'NativeDynamicModuleApply.main()' -- "$choice"
    expect_bytes "$stderr" ''
    [[ $(wc -l < "$stdout") == 7 && $(tail -n 1 "$stdout") == completed ]] ||
        die 'incomplete runtime apply reference'
    cp "$stdout" "$work/$choice.beam.out" || exit
done

run 1 exnative check "$fixture" --native --entry NativeDynamicModuleApply.runtime_code/0 \
    --diagnostics json
check_json 'any(.[]; .code == "EXN-RUNTIME-CODE" and (.message | contains("Code.eval_string/1")))'

run 0 exnative emit-rust "$fixture" --native --entry NativeDynamicModuleApply.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("NativeApplyUpper.render/2") and has("NativeApplyLower.render/2")) and
    (.adapters | has("erlang.apply/3"))' "$report" >/dev/null ||
    { cat "$report" >&2; die 'incomplete runtime module dispatch provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0

for choice in upper lower private absent; do
    run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application" "$choice"
    expect_bytes "$stderr" ''
    diff -u "$work/$choice.beam.out" "$stdout" || die "runtime apply differs for $choice"
    cp "$stdout" "$work/$choice.native.out" || exit
done

finish_part 'Runtime-selected compiled module calls matched pinned OTP'
