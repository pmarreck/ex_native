#!/usr/bin/env bash
# Compare OTP and Elixir process metadata through the native dictionary.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/logger-metadata/process.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''

for target in native actor; do
    entry=main
    if [[ $target == actor ]]; then entry=actors; fi
    run 0 elixir -pa "$work/reference" -e "NativeLoggerProcessMetadata.$entry()"
    expect_bytes "$stderr" ''
    [[ $(tail -n 1 "$stdout") == completed ]] || die 'incomplete BEAM metadata reference'
    cp "$stdout" "$work/$target.beam.out" || exit

    run 0 exnative emit-rust "$fixture" "--$target" --entry "NativeLoggerProcessMetadata.$entry/0" \
        --diagnostics json --out-dir "$work/$target"
    check_json 'all(.[]; .severity != "error")'
    report=$work/$target/reachability.json
    jq -e '
        .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []
        and (.functions | has("logger.get_process_metadata/0") and has("logger.set_process_metadata/1")
             and has("logger.update_process_metadata/1") and has("logger.unset_process_metadata/0"))
        and (.adapters | has("erlang.put/2") and has("erlang.get/1") and has("erlang.erase/1"))
    ' "$report" >/dev/null || { cat "$report" >&2; die "incomplete independent $target metadata coverage"; }

    cargo_home=$work/cargo
    if [[ $target == actor ]]; then cargo_home=$work/cargo-actor; fi
    build_generated "$target" CARGO_HOME="$cargo_home" \
        CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
    for workers in 1 2 4; do
        run 0 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
            "$work/$target/target/x86_64-unknown-linux-musl/release/exnative-application"
        expect_bytes "$stderr" ''
        diff -u "$work/$target.beam.out" "$stdout" || die "$target metadata differs with $workers workers"
        cp "$stdout" "$work/$target-$workers.native.out" || exit
    done
done
finish_part 'Pinned BEAM Logger process metadata matched in both native targets'
