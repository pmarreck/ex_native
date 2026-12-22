#!/usr/bin/env bash
# Compare scanner continuations, actor identity, and retained device data.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/string-io-get-until/get_until.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
run 0 elixir -pa "$work/reference" -e 'NativeStringIoGetUntil.main()'
expect_bytes "$stderr" ''
cp "$stdout" "$work/string-io-get-until.beam.out" || exit

run 0 exnative emit-rust "$fixture" --actor --entry NativeStringIoGetUntil.main/0 \
    --diagnostics json --out-dir "$work/string-io-get-until"
check_json 'all(.[]; .severity != "error")'
report=$work/string-io-get-until/reachability.json
jq -e '
    .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("StringIO.open/2") and has("StringIO.close/1") and has("io.request/2") and has("io.requests/2") and
     has("StringIoScanner.stop_after_three/2") and has("OtherStringIoScanner.until_eof/2"))
' "$report" >/dev/null || { cat "$report" >&2; die 'incomplete independent StringIO callback coverage'; }

build_generated string-io-get-until CARGO_HOME="$work/cargo-actor" \
    CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
for workers in 1 2 4; do
    run 0 env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" \
        "$work/string-io-get-until/target/x86_64-unknown-linux-musl/release/exnative-application"
    diff -u "$work/string-io-get-until.beam.out" "$stdout" || die "StringIO scanner differs with $workers workers"
    expect_bytes "$stderr" ''
    cp "$stdout" "$work/string-io-get-until-$workers.native.out" || exit
done
finish_part 'Pinned BEAM StringIO scanner continuations matched in the native actor runtime'
