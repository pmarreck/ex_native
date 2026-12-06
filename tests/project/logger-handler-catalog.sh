#!/usr/bin/env bash
# Compare sorted handler IDs and sorted filtered views across a removal.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/logger-handler-catalog/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''

for entry in main empty; do
    run 0 exnative emit-rust "$fixture" --actor --entry "NativeLoggerHandlerCatalog.$entry/0" \
        --diagnostics json --out-dir "$work/$entry"
    check_json 'all(.[]; .severity != "error")'
    report=$work/$entry/reachability.json
    jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
        (.functions | has("logger.get_handler_ids/0") and has("logger.get_handler_config/0"))' \
        "$report" >/dev/null || { cat "$report" >&2; die 'incomplete Logger handler catalog provenance'; }
    build_generated "$entry" CARGO_HOME="$work/cargo-actor" \
        CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
done

for workers in 1 2 4; do
    for entry in main empty; do
        run 0 env "ERL_FLAGS=+S $workers:$workers +SDcpu 1 +SDio 1" \
            elixir -pa "$work/reference" -e ":ok = :logger.remove_handler(:default); NativeLoggerHandlerCatalog.$entry()"
        expect_bytes "$stderr" ''
        if [[ $entry == main ]]; then
            expect_bytes "$stdout" $'{:empty, true, true}\n{:ids, [:a, :m, :z]}\n{:configurations, [alpha: 1, beta: 2, gamma: 3]}\n{:single, {:beta, 2}}\n{:updated, [:a, :z], [beta: 2, gamma: 3]}\n{:retained, [alpha: 1, beta: 2, gamma: 3]}\n{:removed, true}\n{:empty, true, true}\ncompleted\n'
        else
            expect_bytes "$stdout" $'{:empty, true, true}\n'
        fi
        cp "$stdout" "$work/$entry-$workers.beam.out" || exit

        run 0 env -i PATH=/unavailable "EXN_WORKER_THREADS=$workers" \
            "$work/$entry/target/x86_64-unknown-linux-musl/release/exnative-application"
        expect_bytes "$stderr" ''
        diff -u "$work/$entry-$workers.beam.out" "$stdout" || die "Logger handler catalog differs with $workers workers"
        cp "$stdout" "$work/$entry-$workers.native.out" || exit
    done
done
finish_part 'Logger handler catalog matched pinned OTP'
