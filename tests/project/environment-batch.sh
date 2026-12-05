#!/usr/bin/env bash
# Raw and public batch updates, including validation before any mutation.
source "$2/common.sh" "$@" || exit
test_env+=(MIX_ENV=dev)

project=$work/batch-project
cp -r --no-preserve=mode,ownership "$fixtures/appenv" "$project" || exit
cp "$fixtures/environment-batch/env_batch.ex" "$project/lib/" || exit
pushd "$project" >/dev/null || exit
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix compile
for entry in main actor_main; do
    run 0 env MIX_BUILD_PATH="$work/beam-mix" mix run --no-start --no-compile \
        -e "EnvBatch.$entry()"
    expect_bytes "$stderr" ''
    completion=complete
    [[ $entry != actor_main ]] || completion='actor complete'
    [[ $(tail -n 1 "$stdout") == "$completion" ]] || die "BEAM batch fixture stopped early in $entry"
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
        --entry "EnvBatch.$entry/0" --diagnostics json --out-dir "$work/batch-$target"
    check_json 'all(.[]; .severity != "error")'
    report=$work/batch-$target/reachability.json
    jq -e '
        .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
        (.adapters | has("application.set_env/1") and has("application.set_env/2") and
          has("Application.put_all_env/1") and has("Application.put_all_env/2"))
    ' "$report" >/dev/null || { cat "$report" >&2; die 'incomplete batch environment provenance'; }
    build_generated "batch-$target" CARGO_HOME="$cargo_home"
    for workers in 1 2 4; do
        run 0 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
            "$work/batch-$target/target/x86_64-unknown-linux-musl/release/exnative-application"
        diff -u "$work/$entry.beam.out" "$stdout" || die "$target environment batch differs with $workers workers"
        expect_bytes "$stderr" ''
    done
done

finish_part 'Pinned BEAM batch updates and validation matched both source targets'
