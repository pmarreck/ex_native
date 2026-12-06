#!/usr/bin/env bash
# Compare byte replacement and the shape of repaired nested chardata.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/logger-formatter-prune/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeLoggerFormatterPrune.main()'
expect_bytes "$stderr" ''
[[ $(wc -l < "$stdout") == 13 && $(tail -n 1 "$stdout") == completed ]] ||
    die 'incomplete formatter pruning reference'
cp "$stdout" "$work/prune.beam.out" || exit

for target in native actor; do
    run 0 exnative emit-rust "$fixture" "--$target" --entry NativeLoggerFormatterPrune.main/0 \
        --diagnostics json --out-dir "$work/$target"
    check_json 'all(.[]; .severity != "error")'
    report=$work/$target/reachability.json
    jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
        (.functions | has("Logger.Formatter.prune/1"))' \
        "$report" >/dev/null || { cat "$report" >&2; die 'incomplete formatter pruning provenance'; }
    if [[ $target == actor ]]; then
        build_generated "$target" CARGO_HOME="$work/cargo-actor" \
            CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
    else
        build_generated "$target" CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
    fi
    run 0 env -i PATH=/unavailable EXN_WORKER_THREADS=2 \
        "$work/$target/target/x86_64-unknown-linux-musl/release/exnative-application"
    expect_bytes "$stderr" ''
    diff -u "$work/prune.beam.out" "$stdout" || die "formatter pruning differs in $target mode"
    cp "$stdout" "$work/$target.native.out" || exit
done

run 0 elixir -pa "$work/reference" -e 'NativeLoggerFormatterPrune.binary_matrix()'
expect_bytes "$stderr" ''
# Each record has a length byte, followed by two, four, or six repaired bytes.
[[ $(wc -c < "$stdout") == 320000 ]] || die 'incomplete formatter byte-pair reference'
cp "$stdout" "$work/matrix.beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry NativeLoggerFormatterPrune.binary_matrix/0 \
    --diagnostics json --out-dir "$work/matrix"
check_json 'all(.[]; .severity != "error")'
report=$work/matrix/reachability.json
jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("Logger.Formatter.prune/1"))' "$report" >/dev/null ||
    { cat "$report" >&2; die 'incomplete formatter byte-pair provenance'; }
build_generated matrix CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/matrix/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
cmp "$work/matrix.beam.out" "$stdout" || die 'formatter pruning differs across all byte pairs'
cp "$stdout" "$work/matrix.native.out" || exit
finish_part 'Logger formatter pruning of malformed UTF-8 and nested chardata matched pinned Elixir'
