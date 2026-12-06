#!/usr/bin/env bash
# Verify the startup state, process identity, and order of both shutdown phases.
source "$2/common.sh" "$@" || exit
test_env+=(MIX_ENV=dev)
project=$work/state-project
cp -r --no-preserve=mode,ownership "$fixtures/application-stop-state" "$project" || exit

run 0 env MIX_BUILD_PATH="$work/native-mix" exnative emit-rust "$project" --actor \
    --entry 'NativeStopContract.main/0' --diagnostics json --out-dir "$work/actor"
check_json 'all(.[]; .severity != "error")'
report=$work/actor/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("NativeStopContract.App.start/2") and
        has("NativeStopContract.App.prep_stop/1") and has("NativeStopContract.App.stop/1"))' \
    "$report" >/dev/null || { cat "$report" >&2; die 'incomplete application shutdown provenance'; }
build_generated actor CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0

pushd "$project" >/dev/null || exit
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix compile
for workers in 1 2 4; do
    run 0 env MIX_BUILD_PATH="$work/beam-mix" "ERL_FLAGS=+S $workers:$workers +SDcpu 1 +SDio 1" \
        mix run --no-start --no-compile -e 'Logger.configure(level: :none); NativeStopContract.main()'
    expect_bytes "$stderr" ''
    expect_bytes "$stdout" $'{:before_start, {:error, {:not_started, :native_stop_contract}}}\n{:unknown, {:error, {:not_started, :no_such_native_app}}}\n{:started, {:ok, [:native_stop_contract]}}\n{:stop_return, :ok}\n{:callback_exited, true}\n{:phases, {true, true}, {true, false, :updated}, :shutdown, nil}\n{:started, {:ok, [:native_stop_contract]}}\n{:stop_return, :ok}\n{:callback_exited, true}\n{:phases, {true, true}, {true, false, :updated}, :shutdown, nil}\n{:fresh_supervisor, true}\n{:after_stop, {:error, {:not_started, :native_stop_contract}}}\n{:resource_retained, true}\ncompleted\n'
    cp "$stdout" "$work/$workers.beam.out" || exit

    run 0 env -i PATH=/unavailable "EXN_WORKER_THREADS=$workers" \
        "$work/actor/target/x86_64-unknown-linux-musl/release/exnative-application"
    expect_bytes "$stderr" ''
    diff -u "$work/$workers.beam.out" "$stdout" ||
        die "application shutdown callback state differs with $workers workers"
    cp "$stdout" "$work/$workers.native.out" || exit
done
popd >/dev/null || exit

finish_part 'Application startup and shutdown state matched pinned OTP'
