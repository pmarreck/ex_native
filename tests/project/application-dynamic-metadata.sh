#!/usr/bin/env bash
# Resolve runtime-selected application metadata from the captured resources.
source "$2/common.sh" "$@" || exit
test_env+=(MIX_ENV=dev)

project=$work/project
cp -r --no-preserve=mode,ownership "$fixtures/application-startup" "$project" || exit
pushd "$project" >/dev/null || exit
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix compile
for scenario in project dependency missing; do
    run 0 env MIX_BUILD_PATH="$work/beam-mix" mix run --no-start --no-compile \
        -e 'NativeAppStartup.DynamicMetadata.main()' -- "$scenario"
    expect_bytes "$stderr" ''
    [[ $(wc -l < "$stdout") == 7 && $(tail -n 1 "$stdout") == completed ]] ||
        die 'incomplete dynamic application metadata reference'
    cp "$stdout" "$work/$scenario.beam.out" || exit
done
popd >/dev/null || exit

for target in native actor; do
    run 0 env MIX_BUILD_PATH="$work/$target-mix" exnative emit-rust "$project" "--$target" \
        --entry NativeAppStartup.DynamicMetadata.main/0 --diagnostics json --out-dir "$work/$target"
    check_json 'all(.[]; .severity != "error")'
    jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
        (.adapters | has("application.get_key/2") and has("application.get_application/1") and
          has("Application.spec/2") and has("Application.get_application/1"))' \
        "$work/$target/reachability.json" >/dev/null || die 'incomplete dynamic metadata provenance'
    cargo_home=$work/cargo
    if [[ $target == actor ]]; then
        cargo_home=$work/cargo-actor
    fi
    build_generated "$target" CARGO_HOME="$cargo_home" \
        CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0

    for scenario in project dependency missing; do
        run 0 env -i PATH=/unavailable EXN_WORKER_THREADS=2 \
            "$work/$target/target/x86_64-unknown-linux-musl/release/exnative-application" "$scenario"
        expect_bytes "$stderr" ''
        diff -u "$work/$scenario.beam.out" "$stdout" || die "dynamic metadata differs on $target for $scenario"
        cp "$stdout" "$work/$target-$scenario.native.out" || exit
    done
done

finish_part 'Runtime-selected application metadata matched pinned BEAM'
