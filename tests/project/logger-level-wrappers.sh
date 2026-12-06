#!/usr/bin/env bash
# Exercise the full pinned inventory of severity-specific Logger wrappers.
source "$2/common.sh" "$@" || exit
generator=$fixtures/logger-level-wrappers/generate.exs
fixture=$work/logger-levels.ex
mkdir "$work/reference" || exit
run 0 elixir "$generator" "$fixture" "$work/exports"
expect_bytes "$stderr" ''
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeLoggerLevelWrappers.main()'
expect_bytes "$stderr" ''
[[ $(wc -l < "$stdout") == 33 && $(tail -n 1 "$stdout") == completed ]] ||
    die 'incomplete Logger wrapper reference'
cp "$stdout" "$work/levels.beam.out" || exit

run 0 exnative emit-rust "$fixture" --actor --entry NativeLoggerLevelWrappers.main/0 \
    --diagnostics json --out-dir "$work/actor"
check_json 'all(.[]; .severity != "error")'
report=$work/actor/reachability.json
jq -e --rawfile exports "$work/exports" '.original == {} and .original_macro_expansions == {} and
    .unmeasured_macro_functions == [] and
    (.functions as $functions |
        all(($exports | split("\n")[] | select(length > 0)); . as $entry | $functions | has($entry)))' \
    "$report" >/dev/null || { cat "$report" >&2; die 'incomplete Logger severity provenance'; }
build_generated actor CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable EXN_WORKER_THREADS=2 \
    "$work/actor/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/levels.beam.out" "$stdout" || die 'Logger severity wrappers differ'
finish_part 'All severity-specific Logger exports matched pinned OTP'
