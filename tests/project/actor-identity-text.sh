#!/usr/bin/env bash
# Compare Erlang identity strings to the corresponding process and reference.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/actor-identity-text/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''

run 0 exnative emit-rust "$fixture" --actor --entry NativeActorIdentityText.main/0 \
    --diagnostics json --out-dir "$work/actor"
check_json 'all(.[]; .severity != "error")'
report=$work/actor/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.adapters | has("erlang.pid_to_list/1") and has("erlang.ref_to_list/1"))' \
    "$report" >/dev/null || { cat "$report" >&2; die 'incomplete actor identity provenance'; }
build_generated actor CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0

for workers in 1 2 4; do
    run 0 env "ERL_FLAGS=+S $workers:$workers +SDcpu 1 +SDio 1" \
        elixir -pa "$work/reference" -e 'NativeActorIdentityText.main()'
    expect_bytes "$stderr" ''
    expect_bytes "$stdout" $'{true, true}\n{true, true}\n{:distinct_pids, true}\n{true, true}\n{:distinct_references, true}\n{:badarg, :badarg}\ncompleted\n'
    cp "$stdout" "$work/$workers.beam.out" || exit
    run 0 env -i PATH=/unavailable "EXN_WORKER_THREADS=$workers" \
        "$work/actor/target/x86_64-unknown-linux-musl/release/exnative-application"
    expect_bytes "$stderr" ''
    diff -u "$work/$workers.beam.out" "$stdout" || die "identity characters differ with $workers workers"
    cp "$stdout" "$work/$workers.native.out" || exit
done
finish_part 'Erlang actor identity text matched the pinned OTP representation'
