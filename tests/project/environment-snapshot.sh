#!/usr/bin/env bash
# Live environment enumeration and the raw and public application specifications.
source "$2/common.sh" "$@" || exit
test_env+=(MIX_ENV=dev)

project=$work/snapshot-project
cp -r --no-preserve=mode,ownership "$fixtures/appenv" "$project" || exit
pushd "$project" >/dev/null || exit
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix compile
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix run --no-start --no-compile \
    -e 'EnvEntrypoint.snapshots()'
expect_bytes "$stderr" ''
cp "$stdout" "$work/snapshots.beam.out" || exit
popd >/dev/null || exit

for target in native actor; do
    run 0 env MIX_BUILD_PATH="$work/$target-mix" exnative emit-rust "$project" "--$target" \
        --entry EnvEntrypoint.snapshots/0 --diagnostics json --out-dir "$work/snapshots-$target"
    check_json 'all(.[]; .severity != "error")'
    report=$work/snapshots-$target/reachability.json
    jq -e '
        .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
        (.adapters | has("application.get_all_env/1") and has("Application.get_all_env/1") and
          has("Application.spec/1") and has("application.get_all_key/1") and has("application.get_key/2"))
    ' "$report" >/dev/null || { cat "$report" >&2; die 'incomplete application snapshot provenance'; }
    cargo_home=$work/cargo
    if [[ $target == actor ]]; then
        cargo_home=$work/cargo-actor
    fi
    build_generated "snapshots-$target" CARGO_HOME="$cargo_home"
    run 0 env -i PATH=/unavailable "$work/snapshots-$target/target/x86_64-unknown-linux-musl/release/exnative-application"
    diff -u "$work/snapshots.beam.out" "$stdout" || die "application snapshots differ on $target"
    expect_bytes "$stderr" ''
done

finish_part 'Pinned BEAM application environment snapshots and specifications matched both source targets'
