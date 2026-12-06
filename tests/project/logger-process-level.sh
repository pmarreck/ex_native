#!/usr/bin/env bash
# Compare local process-level filtering and public module-level aliases.
source "$2/common.sh" "$@" || exit
fixture="$fixtures/logger-process-level/fixture.ex"
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''

run 0 exnative emit-rust "$fixture" --actor --entry NativeLoggerProcessLevel.main/0 \
    --diagnostics json --out-dir "$work/actor"
check_json 'all(.[]; .severity != "error")'
report=$work/actor/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("Logger.get_process_level/1") and has("Logger.delete_process_level/1") and
        has("Logger.Utils.process_level/2"))' "$report" >/dev/null ||
    { cat "$report" >&2; die 'incomplete Logger process-level provenance'; }
build_generated actor CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0

for workers in 1 2 4; do
    run 0 env "ERL_FLAGS=+S $workers:$workers +SDcpu 1 +SDio 1" \
        elixir -pa "$work/reference" -e ':ok = :logger.remove_handler(:default); NativeLoggerProcessLevel.main()'
    expect_bytes "$stderr" ''
    expect_bytes "$stdout" $'[:error, :info, :debug, :emergency, :alert, :critical, :warning, :notice]\n{:initial, nil}\n{:owner, :warning, :warning}\n{:debug_parent, false}\n{:error_parent, true}\n{:child, nil}\n{:debug_child, true}\nforeign process rejected\n{:deleted, nil, :undefined}\n{:debug_reenabled, true}\n[{NativeLoggerProcessLevel, :error}]\n[]\n[]\ncompleted\n'
    cp "$stdout" "$work/$workers.beam.out" || exit

    run 0 env -i PATH=/unavailable "EXN_WORKER_THREADS=$workers" \
        "$work/actor/target/x86_64-unknown-linux-musl/release/exnative-application"
    expect_bytes "$stderr" ''
    diff -u "$work/$workers.beam.out" "$stdout" || die "Logger process levels differ with $workers workers"
    cp "$stdout" "$work/$workers.native.out" || exit
done
finish_part 'Logger process-level filters matched pinned OTP'
