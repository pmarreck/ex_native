#!/usr/bin/env bash
# Compare byte budgets and exact chardata shapes against compiled Elixir.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/logger-formatter-truncate/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''
run 0 elixir -pa "$work/reference" -e 'NativeLoggerFormatterTruncate.main()'
expect_bytes "$stderr" ''
[[ $(wc -l < "$stdout") == 25 && $(tail -n 2 "$stdout") == $':function_clause\ncompleted' ]] ||
    die 'incomplete formatter truncation reference'
cp "$stdout" "$work/truncate.beam.out" || exit

for target in native actor; do
    run 0 exnative emit-rust "$fixture" "--$target" --entry NativeLoggerFormatterTruncate.main/0 \
        --diagnostics json --out-dir "$work/$target"
    check_json 'all(.[]; .severity != "error")'
    report=$work/$target/reachability.json
    jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
        (.functions | has("Logger.Formatter.truncate/2") and has("Logger.Utils.truncate_n/2"))' \
        "$report" >/dev/null || { cat "$report" >&2; die 'incomplete formatter truncation provenance'; }
    if [[ $target == actor ]]; then
        build_generated "$target" CARGO_HOME="$work/cargo-actor" \
            CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
    else
        build_generated "$target" CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
    fi
    run 0 env -i PATH=/unavailable EXN_WORKER_THREADS=2 \
        "$work/$target/target/x86_64-unknown-linux-musl/release/exnative-application"
    expect_bytes "$stderr" ''
    diff -u "$work/truncate.beam.out" "$stdout" || die "formatter truncation differs in $target mode"
    cp "$stdout" "$work/$target.native.out" || exit
done

finish_part 'Logger formatter truncation matched pinned Elixir'
