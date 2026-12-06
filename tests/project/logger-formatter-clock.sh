#!/usr/bin/env bash
# Verify formatter chardata and exact UTC calendar boundaries.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/logger-formatter-clock/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeLoggerFormatterClock.main()'
expect_bytes "$stderr" ''
[[ $(wc -l < "$stdout") == 17 && $(tail -n 1 "$stdout") == completed ]] ||
    die 'incomplete UTC and formatter reference'
cp "$stdout" "$work/clock.beam.out" || exit

for profile in native actor; do
    run 0 exnative emit-rust "$fixture" "--$profile" --entry NativeLoggerFormatterClock.main/0 \
        --diagnostics json --out-dir "$work/$profile"
    check_json 'all(.[]; .severity != "error")'
    report=$work/$profile/reachability.json
    jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
        (.functions | has("Logger.Formatter.format_date/1") and has("Logger.Formatter.format_time/1"))' \
        "$report" >/dev/null || { cat "$report" >&2; die 'incomplete formatter clock provenance'; }
    if [[ $profile == actor ]]; then
        build_generated "$profile" CARGO_HOME="$work/cargo-actor" \
            CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
    else
        build_generated "$profile" CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
    fi

    run 0 env -i PATH=/unavailable EXN_WORKER_THREADS=2 \
        "$work/$profile/target/x86_64-unknown-linux-musl/release/exnative-application"
    expect_bytes "$stderr" ''
    diff -u "$work/clock.beam.out" "$stdout" || die "UTC and formatter clock differ in $profile mode"
    cp "$stdout" "$work/$profile.native.out" || exit
done
finish_part 'Logger formatter clock and UTC calendar conversion matched pinned OTP'
