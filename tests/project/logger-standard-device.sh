#!/usr/bin/env bash
# Compare a custom formatter on each supervised standard device.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/logger-standard-device/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
for workers in 1 2 4; do
    run 0 env "ERL_FLAGS=+S $workers:$workers +SDcpu 1 +SDio 1" \
        elixir -pa "$work/reference" -e ':ok = :logger.remove_handler(:default); NativeLoggerStandardDevice.main()'
    expect_bytes "$stderr" $'[log] message on stderr\n'
    [[ $(grep -Fc '[log] message on stdout' "$stdout") == 1 &&
        $(grep -Fc 'suppressed' "$stdout") == 0 && $(tail -n 1 "$stdout") == completed ]] ||
        die 'incomplete standard logger device reference'
    cp "$stdout" "$work/$workers.beam.out" || exit
    cp "$stderr" "$work/$workers.beam.err" || exit
done

run 0 exnative emit-rust "$fixture" --actor --entry NativeLoggerStandardDevice.main/0 \
    --diagnostics json --out-dir "$work/actor"
check_json 'all(.[]; .severity != "error")'
report=$work/actor/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("logger_std_h.adding_handler/1") and has("logger_std_h.removing_handler/1") and
                  has("logger_std_h.log/2") and has("logger_std_h.filesync/1") and
                  has("NativeLoggerStandardDevice.format/2")) and
    (.adapters | has("erlang.apply/3"))' "$report" >/dev/null ||
    { cat "$report" >&2; die 'incomplete standard logger device provenance'; }
build_generated actor CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0

for workers in 1 2 4; do
    run 0 env -i PATH=/unavailable "EXN_WORKER_THREADS=$workers" \
        "$work/actor/target/x86_64-unknown-linux-musl/release/exnative-application"
    diff -u "$work/$workers.beam.out" "$stdout" || die "logger stdout differs with $workers workers"
    diff -u "$work/$workers.beam.err" "$stderr" || die "logger stderr differs with $workers workers"
    cp "$stdout" "$work/$workers.native.out" || exit
done
finish_part 'Standard Logger devices and custom formatter matched pinned OTP'
