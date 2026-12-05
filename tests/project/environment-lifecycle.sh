#!/usr/bin/env bash
# Application resources, persistent configuration, and running-state checks.
source "$2/common.sh" "$@" || exit
test_env+=(MIX_ENV=dev)

project=$work/lifecycle-project
cp -r --no-preserve=mode,ownership "$fixtures/appenv" "$project" || exit
cp "$fixtures/environment-lifecycle/env_lifecycle.ex" "$project/lib/" || exit
cp "$fixtures/environment-lifecycle/runtime.exs" "$project/config/" || exit
cp "$fixtures/environment-lifecycle/mix.exs" "$project/" || exit
pushd "$project" >/dev/null || exit
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix compile
for entry in main actor_main; do
    run 0 env MIX_BUILD_PATH="$work/beam-mix" mix run --no-start --no-compile \
        -e "EnvLifecycle.$entry()"
    expect_bytes "$stderr" ''
    completion=complete
    [[ $entry != actor_main ]] || completion='actor complete'
    [[ $(tail -n 1 "$stdout") == "$completion" ]] || die "BEAM lifecycle fixture stopped early in $entry"
    cp "$stdout" "$work/$entry.beam.out" || exit
done
popd >/dev/null || exit

for target in native actor; do
    cargo_home=$work/cargo
    entry=main
    if [[ $target == actor ]]; then
        cargo_home=$work/cargo-actor
        entry=actor_main
    fi
    run 0 env MIX_BUILD_PATH="$work/$target-mix" exnative emit-rust "$project" "--$target" \
        --entry "EnvLifecycle.$entry/0" --diagnostics json --out-dir "$work/lifecycle-$target"
    check_json 'all(.[]; .severity != "error")'
    report=$work/lifecycle-$target/reachability.json
    jq -e '
        .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
        (.adapters | has("application.load/1") and has("application.unload/1") and
          has("Application.load/1") and has("Application.unload/1") and
          has("Application.put_env/4") and has("Application.delete_env/3") and
          has("application.set_env/4") and has("application.unset_env/3"))
    ' "$report" >/dev/null || { cat "$report" >&2; die 'incomplete application lifecycle provenance'; }
    build_generated "lifecycle-$target" CARGO_HOME="$cargo_home"
    for workers in 1 2 4; do
        run 0 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
            "$work/lifecycle-$target/target/x86_64-unknown-linux-musl/release/exnative-application"
        diff -u "$work/$entry.beam.out" "$stdout" || die "$target application lifecycle differs with $workers workers"
        expect_bytes "$stderr" ''
    done
done

finish_part 'Pinned BEAM application environment lifecycle and startup matched both source targets'
