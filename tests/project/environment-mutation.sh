#!/usr/bin/env bash
# Erlang and Elixir mutation of the same compiled application environment.
source "$2/common.sh" "$@" || exit
test_env+=(MIX_ENV=dev)

project=$work/mutation-project
cp -r --no-preserve=mode,ownership "$fixtures/appenv" "$project" || exit
pushd "$project" >/dev/null || exit
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix compile
for entry in mutations actor_mutations; do
    run 0 env MIX_BUILD_PATH="$work/beam-mix" mix run --no-start --no-compile \
        -e "EnvEntrypoint.$entry()"
    expect_bytes "$stderr" ''
    cp "$stdout" "$work/$entry.beam.out" || exit
done
popd >/dev/null || exit

for target in native actor; do
    cargo_home=$work/cargo
    entry=mutations
    if [[ $target == actor ]]; then
        cargo_home=$work/cargo-actor
        entry=actor_mutations
    fi
    run 0 env MIX_BUILD_PATH="$work/$target-mix" exnative emit-rust "$project" "--$target" \
        --entry "EnvEntrypoint.$entry/0" --diagnostics json --out-dir "$work/mutations-$target"
    check_json 'all(.[]; .severity != "error")'
    report=$work/mutations-$target/reachability.json
    jq -e '
        .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
        (.adapters | has("application.set_env/3") and has("application.unset_env/2") and
          has("Application.delete_env/2"))
    ' "$report" >/dev/null || { cat "$report" >&2; die 'incomplete environment mutation provenance'; }
    build_generated "mutations-$target" CARGO_HOME="$cargo_home"
    for workers in 1 2 4; do
        run 0 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
            "$work/mutations-$target/target/x86_64-unknown-linux-musl/release/exnative-application"
        diff -u "$work/$entry.beam.out" "$stdout" || die "$target environment mutation differs with $workers workers"
        expect_bytes "$stderr" ''
    done
done

finish_part 'Pinned BEAM application environment setting and deletion matched both source targets'
