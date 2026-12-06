#!/usr/bin/env bash
# Compare per-partition Registry dispatch, callback placement, and completion.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/registry-parallel/dispatch.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeRegistryParallelContract.main()'
expect_bytes "$stderr" ''
[[ $(tail -n 1 "$stdout") == complete ]] || die 'BEAM Registry fixture stopped before its completion marker'
cp "$stdout" "$work/registry-parallel.beam.out" || exit

run 0 exnative emit-rust "$fixture" --actor --entry NativeRegistryParallelContract.main/0     --diagnostics json --out-dir "$work/registry-parallel"
check_json 'all(.[]; .severity != "error")'
report=$work/registry-parallel/reachability.json
jq -e '
    .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("Task.async/1") and has("Task.await/2"))
' "$report" >/dev/null || { cat "$report" >&2; die 'incomplete independent parallel dispatch'; }

build_generated registry-parallel CARGO_HOME="$work/cargo-actor"     CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
for workers in 1 2 4; do
    run 0 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers"         "$work/registry-parallel/target/x86_64-unknown-linux-musl/release/exnative-application"
    diff -u "$work/registry-parallel.beam.out" "$stdout" || die "parallel Registry differs with $workers workers"
    expect_bytes "$stderr" ''
    cp "$stdout" "$work/registry-parallel-$workers.native.out" || exit
done
finish_part 'Pinned BEAM concurrent Registry dispatch matched in the native actor runtime'
