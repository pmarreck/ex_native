#!/usr/bin/env bash
# Compare memory-backed IO requests and scoped device lifetimes with pinned BEAM.
source "$2/common.sh" "$@" || exit
fixtures=$fixtures/string-io-device
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixtures/device.ex"
run 0 elixir -pa "$work/reference" -e 'NativeStringIoDevice.main()'
expect_bytes "$stderr" ''
cp "$stdout" "$work/string-io-device.beam.out" || exit

run 0 exnative emit-rust "$fixtures/device.ex" --actor --entry NativeStringIoDevice.main/0 \
    --diagnostics json --out-dir "$work/string-io-device"
check_json 'all(.[]; .severity != "error")'
report=$work/string-io-device/reachability.json
jq -e '
    .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("StringIO.open/1") and has("StringIO.open/2") and has("StringIO.open/3") and
        has("StringIO.close/1") and has("StringIO.contents/1") and has("StringIO.flush/1")) and
    (.adapters | has("unicode.characters_to_binary/3") and has("IO.inspect/3")) and
    (.functions | has("io.get_password/1") and has("io.requests/2"))
' "$report" >/dev/null || { cat "$report" >&2; die 'incomplete independent StringIO coverage'; }

build_generated string-io-device CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
for workers in 1 2 4; do
    run 0 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
        "$work/string-io-device/target/x86_64-unknown-linux-musl/release/exnative-application"
    diff -u "$work/string-io-device.beam.out" "$stdout" || die "StringIO differs with $workers workers"
    expect_bytes "$stderr" ''
    cp "$stdout" "$work/string-io-device-$workers.native.out" || exit
done

finish_part 'Pinned BEAM StringIO protocol, transcoding, and lifetimes matched in the native actor runtime'
