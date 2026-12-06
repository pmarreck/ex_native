#!/usr/bin/env bash
# Compare synchronous delivery, filtering, and removal against pinned OTP.
source "$2/common.sh" "$@" || exit
fixture="$fixtures/logger-event-dispatch/fixture.ex"
entry=NativeLoggerEventDispatch
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''

run 0 exnative emit-rust "$fixture" --actor --entry "$entry.main/0" \
    --diagnostics json --out-dir "$work/actor"
check_json 'all(.[]; .severity != "error")'
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []' \
    "$work/actor/reachability.json" >/dev/null || {
    cat "$work/actor/reachability.json" >&2
    die 'incomplete independent Logger event dispatch check'
}
build_generated actor CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0

for workers in 1 2 4; do
    run 0 env "ERL_FLAGS=+S $workers:$workers +SDcpu 1 +SDio 1" \
        elixir -pa "$work/reference" -e ":ok = :logger.remove_handler(:default); $entry.main()"
    expect_bytes "$stderr" ''
    [[ $(tail -n 1 "$stdout") == completed ]] || die 'incomplete BEAM dispatch fixture'
    [[ $(grep -Ec '^\{:(first|second),' "$stdout") == 5 ]] || die 'missing BEAM handler deliveries'
    grep -Fxq '{:removed, true}' "$stdout" || die 'missing BEAM handler removal'
    cp "$stdout" "$work/events-$workers.beam.out" || exit

    run 0 env -i PATH=/unavailable "EXN_WORKER_THREADS=$workers" \
        "$work/actor/target/x86_64-unknown-linux-musl/release/exnative-application"
    expect_bytes "$stderr" ''
    diff -u "$work/events-$workers.beam.out" "$stdout" || die 'native Logger dispatch differs from BEAM'
    cp "$stdout" "$work/events-$workers.native.out" || exit
done

finish_part 'Logger report dispatch and filters matched pinned OTP'
