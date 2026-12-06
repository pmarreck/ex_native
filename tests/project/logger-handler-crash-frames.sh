#!/usr/bin/env bash
# Check all callback transfer classes, their filtered frames, and rollback.
source "$2/common.sh" "$@" || exit
fixture="$fixtures/logger-handler-crash-frames/fixture.ex"
entry=NativeLoggerCallbackStackPrefix
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''

run 0 exnative emit-rust "$fixture" --actor --entry "$entry.main/0" \
    --diagnostics json --out-dir "$work/actor"
check_json 'all(.[]; .severity != "error")'
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []' \
    "$work/actor/reachability.json" >/dev/null || {
    cat "$work/actor/reachability.json" >&2
    die 'incomplete independent Logger callback crash check'
}
build_generated actor CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0

for workers in 1 2 4; do
    run 0 env "ERL_FLAGS=+S $workers:$workers +SDcpu 1 +SDio 1" \
        elixir -pa "$work/reference" -e "$entry.main()"
    expect_bytes "$stderr" ''
    [[ $(tail -n 1 "$stdout") == completed ]] || die 'incomplete BEAM callback crash fixture'
    [[ $(grep -c '^{:callback_frames,' "$stdout") == 1 ]] || die 'missing BEAM callback crash observations'
    [[ $(grep -c '^{:rollback, true}$' "$stdout") == 1 ]] || die 'missing BEAM handler rollback'
    cp "$stdout" "$work/crashes-$workers.beam.out" || exit

    run 0 env -i PATH=/unavailable "EXN_WORKER_THREADS=$workers" \
        "$work/actor/target/x86_64-unknown-linux-musl/release/exnative-application"
    expect_bytes "$stderr" ''
    diff -u "$work/crashes-$workers.beam.out" "$stdout" || die 'native Logger callback crash differs from BEAM'
    cp "$stdout" "$work/crashes-$workers.native.out" || exit
done

finish_part 'Logger preserves both user callback frames and stops at the worker boundary'
