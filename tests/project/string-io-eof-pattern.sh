#!/usr/bin/env bash
# An exact EOF argument selects the matching function head before lowering.
source "$2/common.sh" "$@" || exit
fixture=$fixtures/string-io-eof-pattern/control.ex
mkdir "$work/reference" || exit
run 0 elixirc -o "$work/reference" "$fixture"
run 0 elixir -pa "$work/reference" -e 'NativeScanLiteralEof.main()'
expect_bytes "$stderr" ''
cp "$stdout" "$work/string-io-eof-pattern.beam.out" || exit

run 0 exnative emit-rust "$fixture" --native --entry NativeScanLiteralEof.main/0 \
    --diagnostics json --out-dir "$work/string-io-eof-pattern"
check_json 'all(.[]; .severity != "error")'
report=$work/string-io-eof-pattern/reachability.json
jq -e '
    .original == {} and .original_macro_expansions == {} and .unmeasured_macro_functions == [] and
    (.functions | has("NativeScanLiteralEof.callback/2")) and
    (.adapters | has("erlang.list_to_binary/1"))
' "$report" >/dev/null || { cat "$report" >&2; die 'incomplete independent function matching'; }

build_generated string-io-eof-pattern CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_OPT_LEVEL=0
run 0 env -i PATH=/unavailable \
    "$work/string-io-eof-pattern/target/x86_64-unknown-linux-musl/release/exnative-application"
diff -u "$work/string-io-eof-pattern.beam.out" "$stdout" || die 'literal EOF function head differs'
expect_bytes "$stderr" ''
finish_part 'Exact EOF function dispatch through apply/3 matched BEAM'
