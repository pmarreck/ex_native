#!/usr/bin/env bash
# Compare primary Logger configuration and serialized read-modify-write.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/logger-primary/config.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''

for target in native actor; do
    entry=main
    if [[ $target == actor ]]; then entry=concurrent; fi
    run 0 elixir -pa "$work/reference" -e "NativeLoggerPrimaryContract.$entry()"
    expect_bytes "$stderr" ''
    [[ $(tail -n 1 "$stdout") == completed ]] || die 'incomplete BEAM primary Logger reference'
    cp "$stdout" "$work/$target.beam.out" || exit

    run 0 exnative emit-rust "$fixture" "--$target" --entry "NativeLoggerPrimaryContract.$entry/0" \
        --diagnostics json --out-dir "$work/$target"
    check_json 'all(.[]; .severity != "error")'
    report=$work/$target/reachability.json
    jq -e --arg target "$target" '
        .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == []
        and (.functions | has("logger.get_primary_config/0") and has("logger.set_primary_config/1")
          and has("logger.set_primary_config/2")
          and ($target == "actor" or (has("Logger.level/0") and has("logger.update_primary_config/1")
            and has("logger.add_primary_filter/2") and has("logger.remove_primary_filter/1")
            and has("logger.compare_levels/2"))))
    ' "$report" >/dev/null || { cat "$report" >&2; die "incomplete independent $target Logger primary coverage"; }

    cargo_home=$work/cargo
    if [[ $target == actor ]]; then cargo_home=$work/cargo-actor; fi
    build_generated "$target" CARGO_HOME="$cargo_home" \
        CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
    for workers in 1 2 4; do
        run 0 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
            "$work/$target/target/x86_64-unknown-linux-musl/release/exnative-application"
        expect_bytes "$stderr" ''
        diff -u "$work/$target.beam.out" "$stdout" || die "$target Logger config differs with $workers workers"
        cp "$stdout" "$work/$target-$workers.native.out" || exit
    done
done
finish_part 'Pinned BEAM Logger primary configuration matched in both native targets'
