#!/usr/bin/env bash
# Compare OTP report conversion before the format and arguments are rendered.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/logger-format-otp-report/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
counter=native_report_counter_oracle
name=native_report_name_oracle
# Resolve the probe at runtime so Elixir cannot validate and load it before interning the order.
oracle='Enum.each(System.argv(), &String.to_atom/1); module = String.to_atom("Elixir.NativeLoggerReport"); false = :code.is_loaded(module)'
for order in counter-first name-first; do
    case $order in
        counter-first) first=$counter; second=$name ;;
        name-first) first=$name; second=$counter ;;
    esac
    run 0 elixir -pa "$work/reference" -e "$oracle; apply(module, :raw_map_order, [])" -- "$first" "$second"
    expect_bytes "$stderr" ''
    expect_bytes "$stdout" "[:$first, :$second]"$'\n'
    run 0 elixir -pa "$work/reference" -e "$oracle; apply(module, :main, [])" -- "$first" "$second"
    expect_bytes "$stderr" ''
    [[ $(tail -n 1 "$stdout") == completed ]] || die 'incomplete OTP report reference'
    cp "$stdout" "$work/$order.beam.out" || exit
done
diff -u "$work/counter-first.beam.out" "$work/name-first.beam.out" ||
    die 'map order leaked into the report comparison'

run 0 exnative emit-rust "$fixture" --native --entry NativeLoggerReport.main/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
report=$work/native/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("logger.format_otp_report/1") and has("logger.format_report/1") and
                  has("io_lib.printable_unicode_list/1"))' \
    "$report" >/dev/null || { cat "$report" >&2; die 'incomplete OTP report provenance'; }
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/counter-first.beam.out" "$stdout" || die 'OTP report conversion differs'
finish_part 'OTP reports and logger report conversion matched pinned OTP'
