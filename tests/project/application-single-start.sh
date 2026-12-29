#!/usr/bin/env bash
# Compare explicit application startup with the dependency-starting operation.
source "$2/common.sh" "$@" || exit
test_env+=(MIX_ENV=dev)
project=$work/start-project
cp -r --no-preserve=mode,ownership "$fixtures/application-startup" "$project" || exit

run 0 env MIX_BUILD_PATH="$work/native-mix" exnative emit-rust "$project" --actor \
    --entry 'NativeAppSingleStart.main/0' --diagnostics json --out-dir "$work/actor"
check_json 'all(.[]; .severity != "error")'
report=$work/actor/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.adapters | has("Application.start/1") and has("Application.start/2") and
        has("application.start/1") and has("application.start/2") and
        has("Application.ensure_started/1") and has("Application.ensure_started/2") and
        has("application.ensure_started/1") and has("application.ensure_started/2") and
        has("application.ensure_all_started/1"))' "$report" >/dev/null ||
    { cat "$report" >&2; die 'incomplete application startup provenance'; }
build_generated actor CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
if grep -F 'warning: unused variable:' "$stderr" >&2; then
    die 'single application startup emitted an unused binding'
fi

pushd "$project" >/dev/null || exit
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix compile
for workers in 1 2 4; do
    run 0 env MIX_BUILD_PATH="$work/beam-mix" "ERL_FLAGS=+S $workers:$workers +SDcpu 1 +SDio 1" \
        mix run --no-start --no-compile -e 'Logger.configure(level: :none); NativeAppSingleStart.main()'
    expect_bytes "$stderr" ''
    expect_bytes "$stdout" $'{:builtin, {:error, {:already_started, :elixir}}}\n{:needs_dependency, {:error, {:not_started, :native_app_dep}}}\ndependency started\n{:dependency_start, :ok}\n{:dependency_ensure, :ok}\napplication refused startup\n{:callback_error,\n {:error, {:intentional, {NativeAppStartup.Boot, :start, [:normal, 17]}}}}\napplication started\n17\n{:start, :ok}\n{:already_started, {:error, {:already_started, :native_app_startup}}}\n{:ensure_started, :ok}\n{:raw_ensure_started, :ok}\n{:raw_ensure_all_started, {:ok, []}}\n{:stop, :ok}\n{:dependency_retained, true}\napplication started\n17\n{:restart, :ok}\ncompleted\n'
    cp "$stdout" "$work/$workers.beam.out" || exit

    run 0 env -i PATH=/unavailable "EXN_WORKER_THREADS=$workers" \
        "$work/actor/target/x86_64-unknown-linux-musl/release/exnative-application"
    expect_bytes "$stderr" ''
    diff -u "$work/$workers.beam.out" "$stdout" || die "application startup differs with $workers workers"
    cp "$stdout" "$work/$workers.native.out" || exit
done
popd >/dev/null || exit
finish_part 'Single application startup matched pinned OTP'
