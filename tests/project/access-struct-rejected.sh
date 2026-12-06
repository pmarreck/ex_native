#!/usr/bin/env bash
# A bracket path on a struct needs the struct module's own Access callback,
# which native programs cannot select yet: the build reports it at the path.
# The same path on a plain map builds and matches pinned OTP.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/access-struct-rejected/fixture.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
run 1 elixir -pa "$work/reference" -e 'NativeAccessStructRejected.main()'
grep -q 'NativeAccessPlainStruct does not implement the Access behaviour' "$stderr" ||
    die 'BEAM did not report the missing Access behaviour'
run 0 elixir -pa "$work/reference" -e 'NativeAccessStructRejected.supported()'
expect_bytes "$stderr" ''
cp "$stdout" "$work/access-supported.beam.out" || exit

run 1 exnative check "$fixture" --native --entry NativeAccessStructRejected.main/0 \
    --diagnostics json
check_json 'any(.[]; .code == "EXN-UNSUPPORTED" and
    (.message | contains("Access.get_and_update/3 on a struct")) and
    (.span.file | endswith("access-struct-rejected/fixture.ex")) and .span.line == 9)'

run 0 exnative emit-rust "$fixture" --native --entry NativeAccessStructRejected.supported/0 \
    --diagnostics json --out-dir "$work/native"
check_json 'all(.[]; .severity != "error")'
jq -e '.original == {} and (.adapters | has("Access.get_and_update/3"))' \
    "$work/native/reachability.json" >/dev/null || die 'incomplete supported update provenance'
build_generated native CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable "$work/native/target/x86_64-unknown-linux-musl/release/exnative-application"
expect_bytes "$stderr" ''
diff -u "$work/access-supported.beam.out" "$stdout" || die 'supported Access updates differ'
cp "$stdout" "$work/access-supported.native.out" || exit
finish_part 'Bracket updates on a struct are rejected at the path; map brackets and struct dots matched pinned OTP'
