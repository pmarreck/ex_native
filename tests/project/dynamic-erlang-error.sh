#!/usr/bin/env bash
# Runtime-selected erlang:error reasons preserve both normalized and raw terms.
source "$2/common.sh" "$@" || exit
fixtures=$fixtures/dynamic-erlang-error
# Both fixtures must compile under the default branch policy. Keep the
# command and its work budget identical to the other project checks.
for index in "${!test_env[@]}"; do
    if [[ ${test_env[index]} == EXN_ALLOW_MISSING_ELSE=* ]]; then
        unset "test_env[$index]"
    fi
done

check_case() {
    local name=$1 module=$2
    local label="erlang-error-$name"
    local fixture=$fixtures/$name.ex
    mkdir "$work/$name-reference" || exit
    run 0 elixirc -o "$work/$name-reference" "$fixture"
    run 0 elixir -pa "$work/$name-reference" -e "$module.main()"
    expect_bytes "$stderr" ''
    cp "$stdout" "$work/$name.beam.out" || exit

    run 0 exnative emit-rust "$fixture" --actor --entry "$module.main/0" \
        --diagnostics json --out-dir "$work/$label"
    check_json 'all(.[]; .severity != "error")'
    jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
        (.adapters | has("erlang.error/1"))' "$work/$label/reachability.json" >/dev/null || die "$name provenance is incomplete"
    build_generated "$label" CARGO_HOME="$work/cargo-actor" \
        CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
    local workers
    for workers in 1 2 4; do
        run 0 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
            "$work/$label/target/x86_64-unknown-linux-musl/release/exnative-application"
        diff -u "$work/$name.beam.out" "$stdout" || die "$name differs from BEAM with $workers workers"
        expect_bytes "$stderr" ''
        cp "$stdout" "$work/$name-$workers.native.out" || exit
    done
}

check_case normalize DynamicErlangError
check_case device-replies IoBinwriteErrorControl
finish_part 'Runtime Erlang reason normalization and catch payloads match pinned BEAM'
