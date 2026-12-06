#!/usr/bin/env bash
# Compare callback state across transfers and explicit and spontaneous shutdowns.
source "$2/common.sh" "$@" || exit
test_env+=(MIX_ENV=dev)
project=$work/transfer-project
cp -r --no-preserve=mode,ownership "$fixtures/application-stop-transfers" "$project" || exit

run 0 env MIX_BUILD_PATH="$work/native-mix" exnative emit-rust "$project" --actor \
    --entry 'NativeStopContract.main/0' --diagnostics json --out-dir "$work/actor"
check_json 'all(.[]; .severity != "error")'
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("NativeStopContract.App.prep_stop/1") and has("NativeStopContract.App.stop/1"))' \
    "$work/actor/reachability.json" >/dev/null || { cat "$work/actor/reachability.json" >&2; die 'incomplete transfer provenance'; }
build_generated actor CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0

pushd "$project" >/dev/null || exit
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix compile
for workers in 1 2 4; do
    run 0 env MIX_BUILD_PATH="$work/beam-mix" "ERL_FLAGS=+S $workers:$workers +SDcpu 1 +SDio 1" \
        mix run --no-start --no-compile -e 'Logger.configure(level: :none); NativeStopContract.main()'
    expect_bytes "$stderr" ''
    expect_bytes "$stdout" $'{:default, :empty, :default, :shutdown, false}\n{:throw, true, :thrown, :shutdown, false}\n{:exit, true, {:original, :exit}, :shutdown, false}\n{:explicit, true, :updated, :shutdown, false}\n{:root_exit, false, :root_exit, :killed, false}\ncompleted\n'
    cp "$stdout" "$work/$workers.beam.out" || exit

    run 0 env -i PATH=/unavailable "EXN_WORKER_THREADS=$workers" \
        "$work/actor/target/x86_64-unknown-linux-musl/release/exnative-application"
    expect_bytes "$stderr" ''
    diff -u "$work/$workers.beam.out" "$stdout" ||
        die "application shutdown transfer behavior differs with $workers workers"
    cp "$stdout" "$work/$workers.native.out" || exit
done
popd >/dev/null || exit
finish_part 'Application shutdown transfers matched pinned OTP'
