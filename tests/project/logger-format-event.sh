#!/usr/bin/env bash
# Compare string and structured report event rendering, including callback identity.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/logger-format-event/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeLoggerFormatEvent.main()'
expect_bytes "$stderr" ''
[[ $(wc -l < "$stdout") == 10 && $(tail -n 1 "$stdout") == completed ]] ||
    die 'incomplete Logger event reference'
cp "$stdout" "$work/events.beam.out" || exit

run 0 exnative emit-rust "$fixture" --actor --entry NativeLoggerFormatEvent.main/0 \
    --diagnostics json --out-dir "$work/actor"
check_json 'all(.[]; .severity != "error")'
report=$work/actor/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("Logger.Formatter.format_event/2") and
                  has("NativeLoggerFormatEvent.callback/1") and
                  has("NativeLoggerFormatEvent.callback_options/2"))' \
    "$report" >/dev/null || { cat "$report" >&2; die 'incomplete Logger event provenance'; }
build_generated actor CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
for workers in 1 2 4; do
    run 0 env -i PATH=/unavailable "EXN_WORKER_THREADS=$workers" \
        "$work/actor/target/x86_64-unknown-linux-musl/release/exnative-application"
    expect_bytes "$stderr" ''
    diff -u "$work/events.beam.out" "$stdout" || die "Logger format event differs with $workers workers"
    cp "$stdout" "$work/$workers.native.out" || exit
done
finish_part 'Logger strings, report events, and callbacks matched pinned Elixir'
