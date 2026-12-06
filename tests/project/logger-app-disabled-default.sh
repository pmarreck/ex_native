#!/usr/bin/env bash
# Compare the Logger lifecycle with its default handler and translators disabled.
source "$2/common.sh" "$@" || exit
test_env+=(MIX_ENV=dev)
project=$work/logger-boot-project
cp -r --no-preserve=mode,ownership "$fixtures/logger-app-disabled-default" "$project" || exit

run 0 env MIX_BUILD_PATH="$work/native-mix" exnative emit-rust "$project" --actor \
    --entry 'NativeLoggerBoot.main/0' --diagnostics json --out-dir "$work/actor"
check_json 'all(.[]; .severity != "error")'
report=$work/actor/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("Logger.App.start/2") and has("Logger.App.stop/0") and has("Logger.App.stop/1")
    and has("Logger.Utils.translator/2"))' \
    "$report" >/dev/null || { cat "$report" >&2; die 'incomplete Logger application provenance'; }
build_generated actor CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0

pushd "$project" >/dev/null || exit
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix compile
for workers in 1 2 4; do
    run 0 env MIX_BUILD_PATH="$work/beam-mix" "ERL_FLAGS=+S $workers:$workers +SDcpu 1 +SDio 1" \
        mix run --no-start --no-compile probe.exs
    expect_bytes "$stderr" ''
    [[ $(wc -l < "$stdout") == 27 && $(tail -n 1 "$stdout") == completed ]] ||
        die 'incomplete Logger lifecycle reference'
    grep -Fx '{:stopped, :notice, 17, nil, [], false}' "$stdout" >/dev/null ||
        die 'reference did not restore Logger settings'
    [[ $(grep -Fxc '{:stop_again, {:error, {:not_started, :logger}}}' "$stdout") == 2 ]] ||
        die 'reference did not reject both repeated stops'
    cp "$stdout" "$work/$workers.beam.out" || exit

    run 0 env -i PATH=/unavailable "EXN_WORKER_THREADS=$workers" \
        "$work/actor/target/x86_64-unknown-linux-musl/release/exnative-application"
    expect_bytes "$stderr" ''
    diff -u "$work/$workers.beam.out" "$stdout" || die "Logger lifecycle differs with $workers workers"
    cp "$stdout" "$work/$workers.native.out" || exit
done
popd >/dev/null || exit
finish_part 'Logger application lifecycle without a default handler matched pinned OTP'
