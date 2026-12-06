#!/usr/bin/env bash
# Compare raw and cooked filesystem synchronization and descriptor lifetimes.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/file-sync-descriptors/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
expect_bytes "$stderr" ''

for target in native actor; do
    if [[ $target == native ]]; then
        entry=raw
        workers=(2)
        build_options=()
    else
        entry=actor
        workers=(1 2 4)
        build_options=(CARGO_HOME="$work/cargo-actor")
    fi

    run 0 exnative emit-rust "$fixture" "--$target" --entry "NativeFileSyncDescriptors.$entry/0" \
        --diagnostics json --out-dir "$work/$target"
    check_json 'all(.[]; .severity != "error")'
    report=$work/$target/reachability.json
    jq -e '.original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
        (.adapters | has("file.sync/1") and has("file.datasync/1"))' "$report" >/dev/null ||
        { cat "$report" >&2; die 'incomplete file synchronization provenance'; }
    build_generated "$target" "${build_options[@]}" \
        CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0

    for count in "${workers[@]}"; do
        beam_work=$work/$target-$count-beam
        native_work=$work/$target-$count-native
        mkdir "$beam_work" "$native_work" || exit

        (
            cd "$beam_work" || exit
            run 0 env "ERL_FLAGS=+S $count:$count +SDcpu 1 +SDio 1" elixir -pa "$work/reference" \
                -e "NativeFileSyncDescriptors.$entry()"
        ) || exit
        expect_bytes "$stderr" ''
        [[ $(tail -n 1 "$stdout") == "$entry completed" ]] || die 'incomplete file sync reference'
        cp "$stdout" "$work/$target-$count.beam.out" || exit

        (
            cd "$native_work" || exit
            run 0 env -i PATH=/unavailable "EXN_WORKER_THREADS=$count" \
                "$work/$target/target/x86_64-unknown-linux-musl/release/exnative-application"
        ) || exit
        expect_bytes "$stderr" ''
        diff -u "$work/$target-$count.beam.out" "$stdout" ||
            die "file sync differs on $target with $count workers"
        cp "$stdout" "$work/$target-$count.native.out" || exit
    done
done

finish_part 'Raw and cooked file synchronization matched pinned OTP'
