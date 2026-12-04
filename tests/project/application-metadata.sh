#!/usr/bin/env bash
# Captured Mix application metadata and module ownership through both APIs.
source "$2/common.sh" "$@" || exit
test_env+=(MIX_ENV=dev)

project=$work/metadata-project
cp -r --no-preserve=mode,ownership "$fixtures/application-startup" "$project" || exit
pushd "$project" >/dev/null || exit
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix compile
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix run --no-start --no-compile \
    -e 'NativeAppStartup.metadata()'
expect_bytes "$stderr" ''
cp "$stdout" "$work/metadata.beam.out" || exit
popd >/dev/null || exit

for target in native actor; do
    run 0 env MIX_BUILD_PATH="$work/$target-mix" exnative emit-rust "$project" "--$target" \
        --entry NativeAppStartup.metadata/0 --diagnostics json --out-dir "$work/metadata-$target"
    check_json 'all(.[]; .severity != "error")'
    report=$work/metadata-$target/reachability.json
    jq -e '
        .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
        (.adapters | has("application.get_key/2") and has("application.get_application/1") and
          has("Application.spec/2") and has("Application.get_application/1"))
    ' "$report" >/dev/null || { cat "$report" >&2; die 'incomplete application metadata provenance'; }
    cargo_home=$work/cargo
    if [[ $target == actor ]]; then
        cargo_home=$work/cargo-actor
    fi
    build_generated "metadata-$target" CARGO_HOME="$cargo_home"
    run 0 env -i PATH=/unavailable "$work/metadata-$target/target/x86_64-unknown-linux-musl/release/exnative-application"
    diff -u "$work/metadata.beam.out" "$stdout" || die "application metadata differs on $target"
    expect_bytes "$stderr" ''
    cp "$stdout" "$work/metadata-$target.out" || exit
done

finish_part 'Pinned BEAM application metadata and module ownership matched both source targets'
