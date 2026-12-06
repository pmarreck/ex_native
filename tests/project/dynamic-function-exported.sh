#!/usr/bin/env bash
# Check a runtime-selected module without any runtime code loading.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/dynamic-function-exported/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''

run 0 exnative emit-rust "$fixture" --native --entry NativeDynamicFunctionExported.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.adapters | has("erlang.function_exported/3"))' "$report" >/dev/null ||
    { cat "$report" >&2; die 'incomplete dynamic export query provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0

for module in public private missing erlang; do
    run 0 elixir -pa "$work/reference" -e 'NativeDynamicFunctionExported.main()' -- "$module"
    expect_bytes "$stderr" ''
    [[ $(wc -l < "$stdout") == 6 && $(tail -n 1 "$stdout") == completed ]] ||
        die 'incomplete dynamic export reference'
    cp "$stdout" "$work/$module.beam.out" || exit

    run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application" "$module"
    expect_bytes "$stderr" ''
    diff -u "$work/$module.beam.out" "$stdout" || die "export query differs for $module"
    cp "$stdout" "$work/$module.native.out" || exit
done

finish_part 'Runtime-selected function export queries matched pinned OTP'
