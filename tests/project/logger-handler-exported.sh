#!/usr/bin/env bash
# Check bundled Logger callback exports and the BIF's argument validation.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/logger-handler-exported/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeLoggerHandlerExports.main()'
expect_bytes "$stderr" ''
[[ $(tail -n 1 "$stdout") == completed ]] || die 'incomplete BEAM callback export reference'
cp "$stdout" "$work/reference.out" || exit

for target in native actor; do
    run 0 exnative emit-rust "$fixture" "--$target" --entry NativeLoggerHandlerExports.main/0         --diagnostics json --out-dir "$work/$target"
    check_json 'all(.[]; .severity != "error")'
    jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []
      and (.adapters | has("erlang.function_exported/3"))'         "$work/$target/reachability.json" >/dev/null || {
        cat "$work/$target/reachability.json" >&2
        die "incomplete independent $target export check"
    }
    cargo_home=$work/cargo
    if [[ $target == actor ]]; then cargo_home=$work/cargo-actor; fi
    build_generated "$target" CARGO_HOME="$cargo_home"         CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
    run 0 env -i PATH=/unavailable "$work/$target/target/x86_64-unknown-linux-musl/release/exnative-application"
    expect_bytes "$stderr" ''
    diff -u "$work/reference.out" "$stdout" || die "$target callback export results differ"
done
finish_part 'Pinned BEAM Logger callback exports matched in both native targets'
