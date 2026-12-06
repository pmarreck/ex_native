#!/usr/bin/env bash
# Check Logger handler publication and monitored callback failure against OTP.
source "$2/common.sh" "$@" || exit
suite="$fixtures/logger-handler-lifecycle"
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$suite/lifecycle.ex"
expect_bytes "$stderr" ''

qualify() {
    local name=$1 module=$2 workers
    run 0 exnative emit-rust "$suite/$name.ex" --actor --entry "$module.main/0" \
        --diagnostics json --out-dir "$work/$name"
    check_json 'all(.[]; .severity != "error")'
    jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []' \
        "$work/$name/reachability.json" >/dev/null || {
        cat "$work/$name/reachability.json" >&2
        die "incomplete independent Logger $name check"
    }
    build_generated "$name" CARGO_HOME="$work/cargo-actor" \
        CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0

    for workers in 1 2 4; do
        run 0 env "ERL_FLAGS=+S $workers:$workers +SDcpu 1 +SDio 1" \
            elixir -pa "$work/reference" -e "$module.main()"
        expect_bytes "$stderr" ''
        [[ $(tail -n 1 "$stdout") == completed ]] || die "incomplete BEAM Logger $name fixture"
        cp "$stdout" "$work/$name-$workers.beam.out" || exit

        run 0 env -i PATH=/unavailable "EXN_WORKER_THREADS=$workers" \
            "$work/$name/target/x86_64-unknown-linux-musl/release/exnative-application"
        expect_bytes "$stderr" ''
        diff -u "$work/$name-$workers.beam.out" "$stdout" || die "native Logger $name differs from BEAM"
        cp "$stdout" "$work/$name-$workers.native.out" || exit
    done
}

qualify lifecycle NativeLoggerHandlerTransactions || exit
finish_part 'Logger handler lifecycle matched pinned OTP'
