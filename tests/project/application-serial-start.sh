#!/usr/bin/env bash
# Compare ordered multi-application startup, deduplication, and rollback.
source "$2/common.sh" "$@" || exit
test_env+=(MIX_ENV=dev)
project=$work/serial-project
cp -r --no-preserve=mode,ownership "$fixtures/application-startup" "$project" || exit

run 0 env MIX_BUILD_PATH="$work/native-mix" exnative emit-rust "$project" --actor \
    --entry 'NativeAppSerialStart.main/0' --diagnostics json --out-dir "$work/actor"
check_json 'all(.[]; .severity != "error")'
report=$work/actor/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.adapters | has("Application.ensure_all_started/2") and has("application.ensure_all_started/3"))' \
    "$report" >/dev/null || { cat "$report" >&2; die 'incomplete serial application startup provenance'; }
build_generated actor CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
# The empty list has no callbacks. The nonempty lists still need the
# callback failure to report the reason and roll back the dependency.
if grep -F 'warning: unused variable:' "$stderr" >&2; then
    die 'serial application startup emitted an unused binding'
fi

pushd "$project" >/dev/null || exit
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix compile
for workers in 1 2 4; do
    run 0 env MIX_BUILD_PATH="$work/beam-mix" "ERL_FLAGS=+S $workers:$workers +SDcpu 1 +SDio 1" \
        mix run --no-start --no-compile -e 'Logger.configure(level: :none); NativeAppSerialStart.main()'
    expect_bytes "$stderr" ''
    expect_bytes "$stdout" $'{:empty, {:ok, []}}\ndependency started\napplication started\n17\n{:many, {:ok, [:native_app_dep, :native_app_startup]}}\n{:repeat, {:ok, []}}\ndependency started\napplication refused startup\n{:failed,\n {:error,\n  {:native_app_startup,\n   {:intentional, {NativeAppStartup.Boot, :start, [:normal, 17]}}}}}\n{:dependency_released, true}\ncompleted\n'
    cp "$stdout" "$work/$workers.beam.out" || exit

    run 0 env -i PATH=/unavailable "EXN_WORKER_THREADS=$workers" \
        "$work/actor/target/x86_64-unknown-linux-musl/release/exnative-application"
    expect_bytes "$stderr" ''
    diff -u "$work/$workers.beam.out" "$stdout" ||
        die "serial application startup differs with $workers workers"
    cp "$stdout" "$work/$workers.native.out" || exit
done
popd >/dev/null || exit
finish_part 'Serial application startup and rollback matched pinned OTP'
