#!/usr/bin/env bash
# Capture the pinned Logger application resource and project configuration.
source "$2/common.sh" "$@" || exit
test_env+=(MIX_ENV=dev)
project=$work/logger-resource-project
cp -r --no-preserve=mode,ownership "$fixtures/logger-application-resource" "$project" || exit

run 0 env MIX_BUILD_PATH="$work/native-mix" exnative emit-rust "$project" --actor \
    --entry 'NativeLoggerResource.main/0' --diagnostics json --out-dir "$work/actor"
check_json 'all(.[]; .severity != "error")'
report=$work/actor/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.adapters | has("Application.spec/2") and has("application.get_key/2") and
        has("Application.get_application/1") and has("application.get_application/1"))' "$report" >/dev/null ||
    { cat "$report" >&2; die 'incomplete Logger application resource provenance'; }
build_generated actor CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0

pushd "$project" >/dev/null || exit
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix compile
for workers in 1 2 4; do
    run 0 env MIX_BUILD_PATH="$work/beam-mix" "ERL_FLAGS=+S $workers:$workers +SDcpu 1 +SDio 1" \
        mix run --no-start --no-compile -e 'NativeLoggerResource.main()'
    expect_bytes "$stderr" ''
    expect_bytes "$stdout" $'[:kernel, :stdlib, :elixir]\n{Logger.App, []}\n{:ok, ~c"1.20.5"}\n:logger\n{:ok, :logger}\ntrue\n{false, true}\n{:ok, true}\ncompleted\n'
    cp "$stdout" "$work/$workers.beam.out" || exit

    run 0 env -i PATH=/unavailable "EXN_WORKER_THREADS=$workers" \
        "$work/actor/target/x86_64-unknown-linux-musl/release/exnative-application"
    expect_bytes "$stderr" ''
    diff -u "$work/$workers.beam.out" "$stdout" || die "Logger application resource differs with $workers workers"
    cp "$stdout" "$work/$workers.native.out" || exit
done
popd >/dev/null || exit
finish_part 'Logger application resource and configuration matched pinned OTP'
