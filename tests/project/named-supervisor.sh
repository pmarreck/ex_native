#!/usr/bin/env bash
# Check local naming before child startup and cleanup on both exit paths.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/named-supervisor/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''

run 0 exnative emit-rust "$fixture" --actor --entry NativeNamedSupervisor.main/0 \
    --diagnostics json --out-dir "$work/actor"
check_json 'all(.[]; .severity != "error")'
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.adapters | has("Supervisor.start_link/2"))' "$work/actor/reachability.json" >/dev/null ||
    die 'named supervisor used original code'
build_generated actor CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0

for workers in 1 2 4; do
    run 0 env "ERL_FLAGS=+S $workers:$workers +SDcpu 1 +SDio 1" \
        elixir -pa "$work/reference" -e 'Logger.configure(level: :none); NativeNamedSupervisor.main()'
    expect_bytes "$stderr" ''
    expect_bytes "$stdout" $'{:error, {:already_started, :undefined}}\n{:registered_name, []}\n{:error, {:shutdown, {:failed_to_start_child, :refusal, :refused}}}\nnil\n{:name_before_child, true}\n{:collision, true}\n:shutdown\nnil\n{:name_reused, true}\ncompleted\n'
    cp "$stdout" "$work/$workers.beam.out" || exit

    run 0 env -i PATH=/unavailable "EXN_WORKER_THREADS=$workers" \
        "$work/actor/target/x86_64-unknown-linux-musl/release/exnative-application"
    expect_bytes "$stderr" ''
    diff -u "$work/$workers.beam.out" "$stdout" || die "named supervisor differs with $workers workers"
    cp "$stdout" "$work/$workers.native.out" || exit
done
finish_part 'Named supervisor registration and cleanup matched pinned OTP'
