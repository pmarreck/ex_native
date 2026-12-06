#!/usr/bin/env bash
# Check OTP Logger filter decisions, retained events, and error reasons.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/erlang-logger-filters/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeErlangLoggerFilters.main()'
expect_bytes "$stderr" ''
[[ $(wc -l < "$stdout") == 31 && $(tail -n 1 "$stdout") == completed ]] ||
    die 'incomplete Erlang Logger filters reference'
cp "$stdout" "$work/filters.beam.out" || exit

run 0 exnative emit-rust "$fixture" --actor --entry NativeErlangLoggerFilters.main/0 \
    --diagnostics json --out-dir "$work/actor"
check_json 'all(.[]; .severity != "error")'
report=$work/actor/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("logger_filters.domain/2") and has("logger_filters.level/2") and
      has("logger_filters.progress/2") and has("logger_filters.remote_gl/2"))' \
    "$report" >/dev/null || { cat "$report" >&2; die 'incomplete OTP Logger filters provenance'; }
build_generated actor CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable EXN_WORKER_THREADS=2 \
    "$work/actor/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/filters.beam.out" "$stdout" || die 'Erlang Logger filters differ'
cp "$stdout" "$work/actor.native.out" || exit
finish_part 'Erlang Logger filter decisions matched pinned OTP'
