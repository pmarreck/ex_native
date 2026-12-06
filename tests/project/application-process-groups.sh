#!/usr/bin/env bash
# Compare application group ownership, IO forwarding, and unlinked cleanup.
source "$2/common.sh" "$@" || exit
test_env+=(MIX_ENV=dev)
project=$work/process-group-project
cp -r --no-preserve=mode,ownership "$fixtures/application-process-groups" "$project" || exit

run 0 env MIX_BUILD_PATH="$work/native-mix" exnative emit-rust "$project" --actor \
    --entry 'NativeStopContract.main/0' --diagnostics json --out-dir "$work/actor"
check_json 'all(.[]; .severity != "error")'
report=$work/actor/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.adapters | has("application.get_application/0") and has("application.get_application/1"))' \
    "$report" >/dev/null || { cat "$report" >&2; die 'incomplete application ownership provenance'; }
build_generated actor CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0

pushd "$project" >/dev/null || exit
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix compile
for workers in 1 2 4; do
    run 0 env MIX_BUILD_PATH="$work/beam-mix" "ERL_FLAGS=+S $workers:$workers +SDcpu 1 +SDio 1" \
        mix run --no-start --no-compile -e 'Logger.configure(level: :none); NativeStopContract.main()'
    expect_bytes "$stderr" ''
    expect_bytes "$stdout" $'inside application\n{:group, true, true, true, true}\n{:callback_application, {:ok, :native_stop_contract}}\n{:worker_application, {:ok, :native_stop_contract}}\n{:outside_application, :undefined}\n{:stopped, :ok}\n{:root, :shutdown, false}\n{:worker, :killed, false}\n{:callback_process, false}\n{:released_application, :undefined}\ncompleted\n'
    cp "$stdout" "$work/$workers.beam.out" || exit

    run 0 env -i PATH=/unavailable "EXN_WORKER_THREADS=$workers" \
        "$work/actor/target/x86_64-unknown-linux-musl/release/exnative-application"
    expect_bytes "$stderr" ''
    diff -u "$work/$workers.beam.out" "$stdout" || die "application ownership differs with $workers workers"
    cp "$stdout" "$work/$workers.native.out" || exit
done
popd >/dev/null || exit
finish_part 'Application process groups and unlinked cleanup matched pinned OTP'
