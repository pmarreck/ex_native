#!/usr/bin/env bash
# Compare the OTP handler's configuration normalization and update rules.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/logger-standard-handler-config/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeLoggerStandardHandlerConfig.main()'
expect_bytes "$stderr" ''
[[ $(wc -l < "$stdout") == 19 && $(tail -n 1 "$stdout") == completed ]] || die 'incomplete OTP handler configuration reference'
cp "$stdout" "$work/config.beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry NativeLoggerStandardHandlerConfig.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("logger_std_h.check_config/4"))' "$report" >/dev/null ||
    { cat "$report" >&2; die 'incomplete handler configuration provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/config.beam.out" "$stdout" || die 'OTP handler configuration differs'
cp "$stdout" "$work/native.native.out" || exit
finish_part 'OTP standard-handler configuration matched pinned Erlang'
