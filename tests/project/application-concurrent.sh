#!/usr/bin/env bash
# Require two independent startup callbacks to enter before either is released.
source "$2/common.sh" "$@" || exit
test_env+=(MIX_ENV=dev)
project=$work/concurrent-project
cp -r --no-preserve=mode,ownership "$fixtures/application-concurrent" "$project" || exit
pushd "$project" >/dev/null || exit
run 0 env MIX_BUILD_PATH="$work/beam-mix" mix compile
for workers in 1 2 4; do
    run 0 env MIX_BUILD_PATH="$work/beam-mix" "ERL_FLAGS=+S $workers:$workers +SDcpu 1 +SDio 1" \
        mix run --no-start --no-compile -e 'NativeConcurrentStartupProbe.main()'
    expect_bytes "$stderr" ''
    [[ $(tail -n 1 "$stdout") == completed ]] || die 'incomplete concurrent startup reference'
    cp "$stdout" "$work/$workers.beam.out" || exit
done
popd >/dev/null || exit

# One scheduler, so that the frontend's work is the same in every run. With
# two, a code purge forces major collections on a dirty CPU scheduler whose
# cost depends on where the two schedulers are when it comes: in 15 runs the
# emit counted about 98.7 or 117 billion instructions, two modes, against 98.0
# to 98.2 billion in 8 runs with one (docs/plan_context/work-budgets.md). The
# check is about the native program's concurrent startup, which it still runs
# with 1, 2 and 4 workers.
run 0 env 'ERL_FLAGS=+S 1:1' MIX_BUILD_PATH="$work/native-mix" exnative emit-rust "$project" --actor \
    --entry 'NativeConcurrentStartupProbe.main/0' --diagnostics json --out-dir "$work/actor"
check_json 'all(.[]; .severity != "error")'
report=$work/actor/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.adapters | has("Application.ensure_all_started/2") and has("application.ensure_all_started/3"))' \
    "$report" >/dev/null || { cat "$report" >&2; die 'incomplete concurrent startup provenance'; }
build_generated actor CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0

for workers in 1 2 4; do
    run 0 env -i PATH=/unavailable "EXN_WORKER_THREADS=$workers" \
        "$work/actor/target/x86_64-unknown-linux-musl/release/exnative-application"
    expect_bytes "$stderr" ''
    diff -u "$work/$workers.beam.out" "$stdout" ||
        die "concurrent application startup differs with $workers workers"
    cp "$stdout" "$work/$workers.native.out" || exit
done
finish_part 'Concurrent application dependencies and rollback matched pinned OTP'
