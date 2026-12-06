#!/usr/bin/env bash
# Verify optional formatter validation and the leading failure frame.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/logger-formatter-config-validation/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
for workers in 1 2 4; do
    run 0 env "ERL_FLAGS=+S $workers:$workers +SDcpu 1 +SDio 1" \
        elixir -pa "$work/reference" -e 'NativeFormatterConfigProbe.main()'
    expect_bytes "$stderr" ''
    [[ $(wc -l < "$stdout") == 10 && $(tail -n 1 "$stdout") == completed ]] ||
        die 'incomplete formatter validation reference'
    cp "$stdout" "$work/$workers.beam.out" || exit
done

run 0 exnative emit-rust "$fixture" --actor --entry NativeFormatterConfigProbe.main/0 \
    --diagnostics json --out-dir "$work/actor"
check_json 'all(.[]; .severity != "error")'
report=$work/actor/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("logger.add_handler/3") and has("logger.validate_formatter_config/2") and
                  has("NativeFormatterConfigWithCheck.check_config/1")) and
    (.adapters | has("erlang.apply/3") and has("erlang.function_exported/3"))' "$report" >/dev/null ||
    { cat "$report" >&2; die 'incomplete formatter validation provenance'; }
build_generated actor CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0

for workers in 1 2 4; do
    run 0 env -i PATH=/unavailable "EXN_WORKER_THREADS=$workers" \
        "$work/actor/target/x86_64-unknown-linux-musl/release/exnative-application"
    expect_bytes "$stderr" ''
    diff -u "$work/$workers.beam.out" "$stdout" || die "formatter validation differs with $workers workers"
    cp "$stdout" "$work/$workers.native.out" || exit
done
finish_part 'Logger formatter validation matched pinned OTP'
