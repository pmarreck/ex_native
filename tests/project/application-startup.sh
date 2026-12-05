#!/usr/bin/env bash
# Dependency startup and rollback through the public Application API.
source "$2/common.sh" "$@" || exit
test_env+=(MIX_ENV=dev)

project=$work/startup-project
cp -r --no-preserve=mode,ownership "$fixtures/application-startup" "$project" || exit
run 0 env MIX_BUILD_PATH="$work/native-mix" exnative emit-rust "$project" --actor \
    --entry NativeAppStartup.main/0 --diagnostics json --out-dir "$work/application-startup"
check_json 'all(.[]; .severity != "error")'
report=$work/application-startup/reachability.json
jq -e '
    .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.adapters | has("Application.ensure_all_started/1") and has("Application.ensure_all_started/2")) and
    (.functions | has("NativeAppStartup.Boot.start/2") and has("NativeAppStartup.Dependency.start/2"))
' "$report" >/dev/null || { cat "$report" >&2; die 'incomplete application startup provenance'; }

pushd "$project" >/dev/null || exit
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix compile
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix run --no-start --no-compile \
    -e 'Logger.configure(level: :none); NativeAppStartup.main()'
expect_bytes "$stdout" $'dependency started\ntrue\ndependency started\napplication refused startup\nstartup failure carried callback and arguments\ntrue\ndependency started\n{:ok, [:native_app_dep]}\napplication refused startup\nstartup failure carried callback and arguments\ntrue\napplication started\n17\n{:ok, [:native_app_startup]}\n{:ok, []}\ntrue\n'
cp "$stdout" "$work/application-startup.beam.out" || exit
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix run --no-start --no-compile \
    -e 'Logger.configure(level: :none); NativeAppStartup.lifecycle()'
expect_bytes "$stdout" $':ok\ndependency started\n{:parent_loaded, ~c"0.1.0"}\napplication started\n17\n{:ok, [:native_app_dep, :native_app_startup]}\n{:error, {:running, :native_app_startup}}\nlifecycle complete\n'
expect_bytes "$stderr" ''
cp "$stdout" "$work/application-startup-lifecycle.beam.out" || exit
popd >/dev/null || exit

build_generated application-startup CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
for workers in 1 2; do
    run 0 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
        "$work/application-startup/target/x86_64-unknown-linux-musl/release/exnative-application"
    diff -u "$work/application-startup.beam.out" "$stdout" || die "application startup differs with $workers workers"
    expect_bytes "$stderr" ''
    cp "$stdout" "$work/application-startup-$workers.native.out" || exit
done

run 0 env MIX_BUILD_PATH="$work/native-lifecycle-mix" exnative emit-rust "$project" --actor \
    --entry NativeAppStartup.lifecycle/0 --diagnostics json --out-dir "$work/application-startup-lifecycle"
check_json 'all(.[]; .severity != "error")'
report=$work/application-startup-lifecycle/reachability.json
jq -e '
    .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.adapters | has("Application.unload/1") and has("Application.ensure_all_started/1")) and
    (.functions | has("NativeAppStartup.Boot.start/2") and has("NativeAppStartup.Dependency.start/2"))
' "$report" >/dev/null || { cat "$report" >&2; die 'incomplete application startup lifecycle provenance'; }
build_generated application-startup-lifecycle CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
for workers in 1 2 4; do
    run 0 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
        "$work/application-startup-lifecycle/target/x86_64-unknown-linux-musl/release/exnative-application"
    diff -u "$work/application-startup-lifecycle.beam.out" "$stdout" || die "application startup lifecycle differs with $workers workers"
    expect_bytes "$stderr" ''
    cp "$stdout" "$work/application-startup-lifecycle-$workers.native.out" || exit
done

finish_part 'Pinned BEAM application startup, rollback and repeated startup matched with one and two native workers'
